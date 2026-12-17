//! rustfmt for whole notebooks and single cells. Markdown cell bodies are
//! masked so the formatter cannot re-indent prose or fenced code.
use super::paths::{entropy, Result, MAX_SOURCE};
use crate::{notebook_edit, runner};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn rustfmt(path: &Path, source: &str, edition: &str, fragment: bool) -> Result<String> {
    if source.len() > MAX_SOURCE {
        return Err("Source exceeds 1 MiB.".into());
    }
    let scratch = runner::Scratch::new().map_err(|e| e.to_string())?;
    let input = scratch.0.join("input");
    // rustfmt indents block-comment contents, which changes the meaning
    // of Markdown (in particular headings and fenced code). Preserve the
    // exact payload outside the formatter and restore it afterwards.
    let mut notes = Vec::new();
    let text = if fragment {
        format!("fn __rnb_format() {{\n{source}\n}}\n")
    } else if let Ok(layout) = crate::notebook::Notebook::parse(source.to_owned()) {
        let mut masked = source.to_owned();
        let nonce = entropy()?;
        for (i, cell) in layout.cells.iter().enumerate().rev() {
            if notebook_edit::markdown_label(&cell.label).is_none() {
                continue;
            }
            notebook_edit::markdown(&source[cell.start..cell.end])?;
            let content = cell.start
                + source[cell.start..cell.end]
                    .find('\n')
                    .ok_or("Malformed Markdown header")?
                + 1;
            let token = format!("// __rnb_note_{nonce}_{i}__");
            notes.push((
                token.clone(),
                source[content..cell.end]
                    .trim_end_matches(['\r', '\n'])
                    .to_owned(),
            ));
            masked.replace_range(content..cell.end, &format!("    {token}\n\n"));
        }
        masked
    } else {
        source.to_owned()
    };
    fs::write(&input, text).map_err(|e| e.to_string())?;
    let formatter = std::env::var_os("RUSTFMT").unwrap_or_else(|| "rustfmt".into());
    let result = Command::new(formatter)
        .current_dir(path.parent().ok_or("No notebook directory")?)
        .args(["--edition", edition, "--emit", "stdout"])
        .stdin(Stdio::from(
            fs::File::open(input).map_err(|e| e.to_string())?,
        ))
        .output()
        .map_err(|e| {
            format!("Cannot start rustfmt: {e}. Install it with rustup component add rustfmt.")
        })?;
    if !result.status.success() {
        return Err(format!(
            "rustfmt did not change the file:\n{}",
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    let text = String::from_utf8(result.stdout).map_err(|e| e.to_string())?;
    if fragment {
        if text.trim() == "fn __rnb_format() {}" {
            return Ok(String::new());
        }
        Ok(text
            .strip_prefix("fn __rnb_format() {\n")
            .and_then(|s| s.strip_suffix("}\n"))
            .ok_or("Formatter changed the cell wrapper unexpectedly.")?
            .to_string())
    } else if notes.is_empty() {
        Ok(text)
    } else {
        let mut output = String::new();
        let mut restored = 0;
        for line in text.split_inclusive('\n') {
            if let Some((_, body)) = notes.iter().find(|(token, _)| line.trim() == token) {
                output.push_str(body);
                output.push('\n');
                restored += 1;
            } else {
                output.push_str(line);
            }
        }
        if restored != notes.len() {
            return Err("rustfmt changed a Markdown placeholder; no source was saved.".into());
        }
        Ok(output)
    }
}
