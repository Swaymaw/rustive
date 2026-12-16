use crate::notebook::{Cell, Notebook};
use serde_json::Value;

pub type Result<T> = std::result::Result<T, String>;

pub fn markdown_label(label: &str) -> Option<&str> {
    if label == "[md]" {
        Some("")
    } else {
        label.strip_prefix("[md] ")
    }
}

fn unescape(s: &str) -> String {
    let mut text = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '~' {
            match chars.peek() {
                Some('~') => {
                    chars.next();
                    text.push('~');
                }
                Some('o') => {
                    chars.next();
                    text.push_str("/*");
                }
                Some('c') => {
                    chars.next();
                    text.push_str("*/");
                }
                _ => text.push(c),
            }
        } else {
            text.push(c);
        }
    }
    text
}

fn block(label: &str, md: &str) -> String {
    let mut out = format!("    // %% [md] {label}\n");
    if !md.is_empty() {
        for line in md.split('\n') {
            let prefix = if line.starts_with("%%") {
                "    //| "
            } else {
                "    // "
            };
            out.push_str(prefix);
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push('\n');
    out
}

pub fn markdown(code: &str) -> Result<String> {
    let Some((_, body)) = code.split_once('\n') else {
        return Ok(String::new());
    };
    let normalized = body.replace("\r\n", "\n");
    let body = normalized.trim_start();
    if !body.starts_with("/*") {
        let mut lines = Vec::new();
        for line in normalized.trim_end_matches(['\n', '\r']).lines() {
            let line = line.trim_start_matches([' ', '\t']);
            if let Some(text) = line
                .strip_prefix("// ")
                .or_else(|| line.strip_prefix("//| "))
            {
                lines.push(text);
            } else if let Some(text) = line.strip_prefix("//") {
                lines.push(text);
            } else if !line.trim().is_empty() {
                return Err(
                    "Markdown cells can contain only line comments (or one legacy Markdown block)."
                        .into(),
                );
            } else {
                lines.push("");
            }
        }
        return Ok(lines.join("\n"));
    }
    let body = body
        .strip_prefix("/* rnb:markdown\n")
        .ok_or("Legacy Markdown comments must use /* rnb:markdown.")?;
    let payload = body
        .trim_end()
        .strip_suffix("*/")
        .ok_or("Markdown cell is missing the closing comment.")?;
    if payload.contains("/*") || payload.contains("*/") {
        return Err(
            "Markdown comment delimiters must be escaped. Use the Markdown editor in Lab.".into(),
        );
    }
    let (body, closing_indent) = payload
        .rsplit_once('\n')
        .ok_or("Malformed Markdown comment.")?;
    if !closing_indent.trim().is_empty() {
        return Err("Close a Markdown cell comment on a separate line.".into());
    }
    Ok(unescape(body))
}

fn selected<'a>(layout: &'a Notebook, cmd: &Value) -> Result<(usize, &'a Cell)> {
    let i = cmd["cell"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .and_then(|n| n.checked_sub(1))
        .ok_or("Cell does not exist.")?;
    Ok((i, layout.cells.get(i).ok_or("Cell does not exist.")?))
}
impl Cell {
    pub(crate) fn body_start(&self, source: &str) -> usize {
        let code = &source[self.start..self.end];
        if code.trim_start().starts_with("// %%") {
            self.start + code.find('\n').map_or(code.len(), |n| n + 1)
        } else {
            self.start
        }
    }
}

fn movable(source: &str, cell: &Cell) -> String {
    let span = &source[cell.start..cell.end];
    let mut text = if span.trim_start().starts_with("// %%") {
        span.to_owned()
    } else {
        // An implicit preamble must acquire a delimiter when it moves.
        format!("    // %% {}\n{}", cell.label, span)
    };
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

pub fn apply(source: &str, action: &str, cmd: &Value) -> Result<String> {
    let layout = Notebook::parse(source.to_owned())?;
    let mut next = source.to_owned();
    match action {
        "add_cell" => {
            let requested = cmd["cell"].as_u64().and_then(|n| usize::try_from(n).ok());
            let pos = match requested {
                Some(0) => layout.cells.first().map_or(layout.close_brace, |c| c.start),
                Some(i) => {
                    let cell = layout.cells.get(i - 1).ok_or("Cell does not exist.")?;
                    if cmd["where"] == "above" {
                        cell.start
                    } else {
                        cell.end
                    }
                }
                None => layout.close_brace,
            };
            let is_md = cmd["kind"] == "markdown";
            let label = cmd["label"]
                .as_str()
                .unwrap_or(if is_md { "Markdown" } else { "New cell" })
                .trim();
            if label.len() > 96
                || label.chars().any(char::is_control)
                || (!is_md && markdown_label(label).is_some())
            {
                return Err("Enter a short, single-line cell title.".into());
            }
            let extra = if is_md {
                block(label, "")
            } else {
                format!("    // %% {label}\n\n")
            };
            let newline = if source[..pos].ends_with('\n') {
                ""
            } else {
                "\n"
            };
            // Inserting before an implicit preamble must preserve it as a
            // distinct code cell, rather than absorb it into the new cell.
            let implicit = layout
                .cells
                .iter()
                .find(|cell| cell.start == pos)
                .is_some_and(|cell| {
                    !source[cell.start..cell.end]
                        .trim_start()
                        .starts_with("// %%")
                        && source[cell.start..cell.end].trim().len() > 0
                });
            let boundary = if implicit { "    // %% preamble\n" } else { "" };
            next.insert_str(pos, &format!("{newline}{extra}{boundary}"));
        }
        "delete_cell" => {
            let (_, c) = selected(&layout, cmd)?;
            next.replace_range(c.start..c.end, "");
        }
        "save_markdown" => {
            let (_, c) = selected(&layout, cmd)?;
            let label = markdown_label(&c.label).ok_or("Select a Markdown cell.")?;
            let draft = cmd["source"].as_str().ok_or("Missing Markdown source.")?;
            if draft.contains('\0') {
                return Err("Markdown contains a NUL byte.".into());
            }
            next.replace_range(c.start..c.end, &block(label, draft));
        }
        "move_cell" => {
            let (i, _) = selected(&layout, cmd)?;
            let j = match cmd["direction"].as_str() {
                Some("up") => i.checked_sub(1),
                Some("down") => i.checked_add(1),
                _ => None,
            }
            .filter(|j| *j < layout.cells.len())
            .ok_or("Cannot move the cell in that direction.")?;
            let a = &layout.cells[i.min(j)];
            let b = &layout.cells[i.max(j)];
            if !next[..a.start].ends_with('\n') {
                next.replace_range(
                    a.start..b.end,
                    &format!("\n{}{}", movable(source, b), movable(source, a)),
                );
            } else {
                next.replace_range(
                    a.start..b.end,
                    &format!("{}{}", movable(source, b), movable(source, a)),
                );
            }
        }
        _ => return Err("Unknown cell change.".into()),
    }
    Notebook::parse(next.clone())?;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn markdown_survives_rust_delimiters_and_unicode() {
        let original = "fn main() {\n// %% Rust\nlet x=2;\nprintln!(\"{x}\");\n}\n";
        let add = apply(
            original,
            "add_cell",
            &json!({"cell":1,"where":"above","kind":"markdown"}),
        )
        .unwrap();
        let payload = "# 東京\n`/*` and `*/`\n/*/ * /* ~ ~o */\n// %% not a delimiter\n";
        let next = apply(&add, "save_markdown", &json!({"cell":1,"source":payload})).unwrap();
        let nb = Notebook::parse(next.clone()).unwrap();
        assert_eq!(nb.cells.len(), 2);
        let pos = &nb.cells[0];
        assert_eq!(markdown(&next[pos.start..pos.end]).unwrap(), payload);
    }
    #[test]
    fn moving_implicit_preamble_keeps_two_cells() {
        let source = "fn main() {let x=1;\n// %% second\nprintln!(\"two\");\n}";
        let result = apply(source, "move_cell", &json!({"cell":2,"direction":"up"})).unwrap();
        let nb = Notebook::parse(result).unwrap();
        assert_eq!(
            nb.cells
                .iter()
                .map(|c| c.label.as_str())
                .collect::<Vec<_>>(),
            ["second", "preamble"]
        );
    }
}
