mod recover;

use std::ops::Range;
use syn::{spanned::Spanned, Item};

#[derive(Debug)]
pub struct Cell {
    pub label: String,
    pub line: usize,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl Cell {
    /// Offset of the first byte after this cell's `// %%` marker line, or
    /// the cell start for an implicit preamble without a marker.
    pub(crate) fn body_start(&self, source: &str) -> usize {
        let code = &source[self.start..self.end];
        if code.trim_start().starts_with("// %%") {
            self.start + code.find('\n').map_or(code.len(), |n| n + 1)
        } else {
            self.start
        }
    }
}

pub struct Notebook {
    #[cfg(test)]
    source: String,
    pub(crate) open_brace: usize,
    pub(crate) close_brace: usize,
    pub cells: Vec<Cell>,
}

fn line(source: &str, offset: usize) -> usize {
    source.as_bytes()[..offset]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

// Only called outside statements. Within a gap, nested block comments may
// contain arbitrary standalone lines; skip the entire comment.
fn gap_markers(source: &str, gap: Range<usize>, result: &mut Vec<(usize, String)>) {
    let bytes = source.as_bytes();
    let mut i = gap.start;
    while i < gap.end {
        match bytes.get(i..i + 2) {
            Some(b"/*") => {
                i += 2;
                let mut depth = 1usize;
                while depth != 0 && i < gap.end {
                    match bytes.get(i..i + 2) {
                        Some(b"/*") => {
                            depth += 1;
                            i += 2;
                        }
                        Some(b"*/") => {
                            depth -= 1;
                            i += 2;
                        }
                        _ => i += 1,
                    }
                }
            }
            Some(b"//") => {
                let end = source[i..gap.end].find('\n').map_or(gap.end, |n| i + n);
                let start = source[..i].rfind('\n').map_or(0, |n| n + 1);
                if source[start..i].trim().is_empty() {
                    if let Some(tail) = source[i..end].strip_prefix("// %%") {
                        if tail.is_empty() || tail.starts_with(char::is_whitespace) {
                            result.push((start, tail.trim().to_owned()));
                        }
                    }
                }
                i = end;
            }
            _ => i += 1,
        }
    }
}

impl Notebook {
    pub fn parse(source: String) -> Result<Self, String> {
        let file = match syn::parse_file(&source) {
            Ok(file) => file,
            Err(error) => {
                let message = format!(
                    "Notebook syntax at line {}: {error}",
                    error.span().start().line
                );
                return recover::recover(source, message);
            }
        };
        let mut mains = file.items.iter().filter_map(|item| match item {
            Item::Fn(f) if f.sig.ident == "main" => Some(f),
            _ => None,
        });
        let main = mains.next().ok_or("Expected one top-level fn main")?;
        if mains.next().is_some() {
            return Err("Expected one top-level fn main, found more than one".into());
        }
        // syn strips a BOM and the shebang text before generating byte ranges.
        // Restore those offsets before slicing the original file.
        let skip = crate::syntax::file_offset(&source, &file);
        let open = skip + main.block.brace_token.span.open().byte_range().end;
        let close = skip + main.block.brace_token.span.close().byte_range().start;
        let body_start = main
            .attrs
            .iter()
            .filter(|attr| matches!(attr.style, syn::AttrStyle::Inner(_)))
            .map(|attr| skip + attr.span().byte_range().end)
            .max()
            .unwrap_or(open);
        let mut previous = body_start;
        let mut markers = vec![];
        let mut first_statement = close;
        for stmt in &main.block.stmts {
            let span = stmt.span().byte_range();
            let span = (skip + span.start)..(skip + span.end);
            if span.start < previous || span.end > close || span.start >= span.end {
                return Err("Unexpected parser offsets in main; cannot split safely".into());
            }
            first_statement = first_statement.min(span.start);
            gap_markers(&source, previous..span.start, &mut markers);
            previous = span.end;
        }
        gap_markers(&source, previous..close, &mut markers);

        if markers.first().is_none_or(|(at, _)| first_statement < *at) {
            markers.insert(0, (open, "preamble".into()));
        }
        let cells = markers
            .iter()
            .enumerate()
            .map(|(i, (at, label))| Cell {
                start: *at,
                label: label.clone(),
                line: line(&source, *at),
                end: markers.get(i + 1).map_or(close, |(at, _)| *at),
            })
            .collect();
        Ok(Self {
            #[cfg(test)]
            source,
            open_brace: open,
            close_brace: close,
            cells,
        })
    }

    // Preserve original offsets in the header/footer while excluding cells.
    pub(crate) fn skeleton(&self, source: &str) -> String {
        let mut buf = source.as_bytes().to_vec();
        crate::syntax::blank(&mut buf[self.open_brace..self.close_brace]);
        String::from_utf8(buf).expect("blanking preserves UTF-8")
    }

    #[cfg(test)]
    fn prefix(&self, n: usize) -> Result<String, String> {
        let cell = n
            .checked_sub(1)
            .and_then(|i| self.cells.get(i))
            .ok_or_else(|| format!("Cell must be between 1 and {}", self.cells.len()))?;
        let mut bytes = self.source.as_bytes().to_vec();
        crate::syntax::blank(&mut bytes[cell.end..self.close_brace]);
        String::from_utf8(bytes).map_err(|_| "Invalid prefix offsets".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_rust_constructs_and_keeps_unicode_offsets() {
        let src = r####"// %% outside
fn main() {
    // %% start
    let café = r###"text
// %% fake in raw
"###;
    let _ = (
        café,
        // %% fake in expression
        7,
    );
    {
        // %% fake nested
        let _lifetime: &'static str = "é🚀";
    }
    /* outer /* inner */
// %% fake in comment
    */
    println!(
        // %% fake in macro
        "{café}"
    );
    // %%suffix
    // %% next
    println!("late café 🚀");
}
// %% outside
fn helper() {}
"####;
        let nb = Notebook::parse(src.into()).unwrap();
        assert_eq!(
            nb.cells
                .iter()
                .map(|c| c.label.as_str())
                .collect::<Vec<_>>(),
            ["start", "next"]
        );
        let prefix = nb.prefix(1).unwrap();
        assert_eq!(prefix.len(), src.len());
        assert_eq!(prefix.lines().count(), src.lines().count());
        assert!(prefix.contains("fake in raw") && prefix.contains("fn helper()"));
        assert!(!prefix.contains("late café"));
        syn::parse_file(&prefix).unwrap();
        assert_eq!(nb.prefix(2).unwrap(), src);
    }

    #[test]
    fn preamble_inline_markers_and_crlf() {
        let src = "fn main() {\r\nlet x = 1; // %% inline\r\n// %% visible\r\nprintln!(\"{x}\");\r\n}\r\n";
        let nb = Notebook::parse(src.into()).unwrap();
        assert_eq!(nb.cells.len(), 2);
        assert_eq!(nb.cells[0].label, "preamble");
        assert_eq!(nb.cells[1].line, 3);
        assert_eq!(nb.prefix(1).unwrap().matches("\r\n").count(), 5);
        assert!(nb.prefix(0).is_err() && nb.prefix(3).is_err());
    }

    #[test]
    fn retains_bom_shebang_and_main_inner_attributes() {
        let src = concat!(
            "\u{feff}",
            r##"#!/usr/bin/env rustx
fn main() {
#![doc = r#"a
// %% hidden
b"#]
// %% first
let x = 7;
// %% second
println!("{x}");
}"##
        );
        let nb = Notebook::parse(src.into()).unwrap();
        assert_eq!(nb.cells.len(), 2);
        assert_eq!(nb.cells[0].line, 6);
        let prefix = nb.prefix(1).unwrap();
        assert!(prefix.starts_with("\u{feff}#!/"));
        assert!(prefix.contains("// %% hidden"));
        assert!(!prefix.contains("println!"));
        syn::parse_file(&prefix).unwrap();
    }

    #[test]
    fn requires_a_unique_top_level_main() {
        for src in ["mod a { fn main() {} }", "fn main() {} fn main() {}"] {
            assert!(Notebook::parse(src.into()).is_err());
        }
        assert_eq!(
            Notebook::parse("fn main() {}".into()).unwrap().cells.len(),
            1
        );
    }
}
