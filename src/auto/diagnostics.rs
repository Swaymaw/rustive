use super::{native_plan::Epilogue, plan::GeneratedCell};
use serde_json::Value;
use std::{collections::BTreeMap, fmt::Write, path::Path};

const WRAPPER: &str = "generated-cell-wrapper.rs";

fn generated_span(span: &Value) -> Option<&Value> {
    if span["file_name"]
        .as_str()
        .is_some_and(|name| name == WRAPPER || name == "src/main.rs")
    {
        Some(span)
    } else if span["expansion"]["span"].is_object() {
        generated_span(&span["expansion"]["span"])
    } else {
        None
    }
}

fn cell_at(mapping: &[GeneratedCell], line: usize) -> Option<&GeneratedCell> {
    mapping
        .iter()
        .find(|cell| cell.start <= line && line < cell.end)
}

pub fn map_runtime(
    text: &str,
    path: &Path,
    lines: &[GeneratedCell],
    shared_lines: usize,
) -> String {
    let prefix = format!("{WRAPPER}:");
    let mut rest = text;
    let mut mapped = String::new();
    while let Some((head, tail)) = rest.split_once(&prefix) {
        mapped.push_str(head);
        let size = tail.bytes().take_while(u8::is_ascii_digit).count();
        if let Some(n) = tail[..size]
            .parse::<usize>()
            .ok()
            .filter(|_| tail[size..].starts_with(':'))
        {
            if let Some(original) = cell_at(lines, n)
                .map(|cell| cell.original_line(n))
                .or_else(|| (n <= shared_lines).then_some(n))
            {
                let _ = write!(mapped, "{}:{original}", path.display());
                rest = &tail[size..];
                continue;
            }
        }
        mapped.push_str(&prefix);
        rest = tail;
    }
    mapped.push_str(rest);
    mapped
}

pub fn compiler(
    stdout: &str,
    path: &Path,
    mapping: &[GeneratedCell],
    shared_lines: usize,
    requested: usize,
) -> BTreeMap<usize, String> {
    let mut errors = BTreeMap::<usize, String>::new();
    for message in stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|v| v["reason"] == "compiler-message" || v["$message_type"] == "diagnostic")
    {
        let diagnostic = if message["reason"] == "compiler-message" {
            &message["message"]
        } else {
            &message
        };
        if diagnostic["level"] != "error" {
            continue;
        }
        let spans = diagnostic["spans"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        let owner = spans
            .iter()
            .filter(|s| s["is_primary"] == true)
            .filter_map(generated_span)
            .filter_map(|s| s["line_start"].as_u64())
            .find_map(|line| cell_at(mapping, line as usize))
            .map_or(requested, |cell| cell.cell);
        let out = errors.entry(owner).or_default();
        if !out.is_empty() {
            out.push('\n');
        }
        let code = diagnostic["code"]["code"].as_str().unwrap_or_default();
        let message = diagnostic["message"]
            .as_str()
            .unwrap_or("Compiler rejected Rust");
        let _ = writeln!(
            out,
            "error{}: {message}",
            if code.is_empty() {
                String::new()
            } else {
                format!("[{code}]")
            }
        );
        for span in spans {
            let location = generated_span(span).unwrap_or(span);
            let mut line = location["line_start"].as_u64().unwrap_or(0) as usize;
            let mut col = location["column_start"].as_u64().unwrap_or(0);
            let mut file = location["file_name"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            if generated_span(span).is_some() {
                if let Some(cell) = cell_at(mapping, line) {
                    let mapped = cell.original_line(line);
                    if !cell.contains_body_line(line) {
                        col = 1;
                    }
                    line = mapped;
                    file = path.display().to_string();
                } else if line <= shared_lines {
                    file = path.display().to_string();
                } else {
                    continue;
                }
            }
            let label = span["label"].as_str().unwrap_or_default();
            let _ = writeln!(
                out,
                "  {} {file}:{line}:{col}{}",
                if span["is_primary"] == true {
                    "-->"
                } else {
                    "  ="
                },
                if label.is_empty() {
                    String::new()
                } else {
                    format!(": {label}")
                }
            );
        }
        if let Some(children) = diagnostic["children"].as_array() {
            for child in children {
                if let Some(message) = child["message"].as_str().filter(|s| !s.is_empty()) {
                    let level = child["level"].as_str().unwrap_or("note");
                    let _ = writeln!(out, "  {level}: {message}");
                }
            }
        }
    }
    errors
}

/// Epilogue statements (see `native_plan`) named by compiler errors, with a
/// short reason. Any error span on an epilogue line means that value cannot
/// be kept beyond the cell as written.
pub fn epilogue(stdout: &str, lines: &BTreeMap<usize, Epilogue>) -> BTreeMap<Epilogue, String> {
    fn spans<'a>(diagnostic: &'a Value, out: &mut Vec<&'a Value>) {
        out.extend(diagnostic["spans"].as_array().into_iter().flatten());
        for child in diagnostic["children"].as_array().into_iter().flatten() {
            spans(child, out);
        }
    }
    let mut hits = BTreeMap::new();
    for diagnostic in stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|d| d["$message_type"] == "diagnostic" && d["level"] == "error")
    {
        let mut found = Vec::new();
        spans(&diagnostic, &mut found);
        let code = diagnostic["code"]["code"].as_str().unwrap_or_default();
        let reason = match code {
            "E0382" | "E0505" | "E0507" | "E0509" => "it is moved before the cell ends".to_owned(),
            "E0597" | "E0716" | "E0515" | "E0521" | "E0373" | "E0759" => {
                "it borrows data that ends with the cell".to_owned()
            }
            _ => diagnostic["message"]
                .as_str()
                .unwrap_or("rustc rejected it")
                .to_owned(),
        };
        for span in found {
            if span["file_name"] != WRAPPER {
                continue;
            }
            let Some(line) = span["line_start"].as_u64() else {
                continue;
            };
            if let Some(statement) = lines.get(&(line as usize)) {
                hits.entry(statement.clone())
                    .or_insert_with(|| reason.clone());
            }
        }
    }
    hits
}
