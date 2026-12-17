//! Shared helpers for slicing Rust source by `syn` spans without changing
//! byte offsets or line numbers.
use proc_macro2::Span;
use std::ops::Range;

/// A cell is parsed as `{\n<cell>\n}` so `syn` sees one block. Spans in that
/// block are offset by this prefix relative to the cell text.
const BLOCK_PREFIX: usize = 2;

/// Parse cell text as the statements of a block.
pub fn parse_block(code: &str) -> syn::Result<syn::Block> {
    syn::parse_str(&format!("{{\n{code}\n}}"))
}

/// Byte range in the cell text for a span produced by [`parse_block`].
pub fn cell_range(span: Span) -> Range<usize> {
    let r = span.byte_range();
    r.start - BLOCK_PREFIX..r.end - BLOCK_PREFIX
}

/// `syn` drops a UTF-8 BOM and the shebang line before computing file
/// offsets. Add this to its byte ranges to slice the original source.
pub fn file_offset(source: &str, file: &syn::File) -> usize {
    source.strip_prefix('\u{feff}').map_or(0, |_| 3) + file.shebang.as_ref().map_or(0, String::len)
}

/// Replace everything except line breaks with spaces. Offsets, UTF-8
/// validity of the surrounding text and line numbers stay unchanged.
pub fn blank(bytes: &mut [u8]) {
    for b in bytes {
        if !matches!(*b, b'\r' | b'\n') {
            *b = b' ';
        }
    }
}

/// [`blank`] for a string slice.
pub fn blanked(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    blank(&mut bytes);
    String::from_utf8(bytes).expect("blanking keeps ASCII line breaks and spaces")
}

/// Count of `\n` in `text`, used to keep generated code mapped to lines.
pub fn lines(text: &str) -> usize {
    text.bytes().filter(|&b| b == b'\n').count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::spanned::Spanned;

    #[test]
    fn cell_ranges_slice_the_original_cell_text() {
        let code = "let café = 1;\nprintln!(\"{café}\");";
        let block = parse_block(code).unwrap();
        let ranges: Vec<_> = block.stmts.iter().map(|s| cell_range(s.span())).collect();
        assert_eq!(&code[ranges[0].clone()], "let café = 1;");
        assert_eq!(&code[ranges[1].clone()], "println!(\"{café}\");");
    }

    #[test]
    fn file_offsets_account_for_bom_and_shebang() {
        let source = "\u{feff}#!/usr/bin/env run\nfn main() {}\n";
        let file = syn::parse_file(source).unwrap();
        let item = file.items[0].span().byte_range();
        let skip = file_offset(source, &file);
        assert!(source[item.start + skip..].starts_with("fn main"));
    }

    #[test]
    fn blanking_preserves_lines_and_length() {
        let text = "a é\r\nb\n";
        let out = blanked(text);
        assert_eq!(out.len(), text.len());
        assert_eq!(out.lines().count(), text.lines().count());
        assert!(out.trim().is_empty());
    }
}
