//! A conservative layout fallback for malformed Rust cells. The ordinary
//! syn-based parser remains authoritative when the notebook is valid Rust.
use super::{gap_markers, line, Cell, Notebook};
use syn::Item;

// Skip multiline Rust literals and comments when looking for boundaries.
// Char literals get a bounded scan so a lifetime like 'a isn't taken for one.
fn raw_end(s: &[u8], at: usize) -> Option<usize> {
    let mut i = at + 1;
    while s.get(i) == Some(&b'#') {
        i += 1;
    }
    if s.get(i) != Some(&b'"') {
        return None;
    }
    let hashes = i - at - 1;
    i += 1;
    while i < s.len() {
        if s[i] == b'"'
            && s.get(i + 1..i + 1 + hashes)
                .is_some_and(|tail| tail.iter().all(|&b| b == b'#'))
        {
            return Some(i + 1 + hashes);
        }
        i += 1;
    }
    Some(s.len())
}

fn char_end(s: &str, at: usize) -> Option<usize> {
    let mut i = at + 1;
    let ch = s[i..].chars().next()?;
    i += ch.len_utf8();
    if ch == '\\' {
        let escape = s.as_bytes().get(i)?;
        i += 1;
        if *escape == b'x' {
            i += 2;
        } else if *escape == b'u' && s.as_bytes().get(i) == Some(&b'{') {
            i += s.get(i..)?.find('}')? + 1;
        }
    }
    (s.as_bytes().get(i) == Some(&b'\'')).then_some(i + 1)
}

#[derive(Default)]
struct Tokens {
    markers: Vec<(usize, String)>,
    opens: Vec<usize>,
    closes: Vec<usize>,
}

fn scan(source: &str) -> Tokens {
    let b = source.as_bytes();
    let mut tokens = Tokens::default();
    let mut i = 0;
    while i < b.len() {
        match b.get(i..i + 2) {
            Some(b"//") => {
                let end = source[i..].find('\n').map_or(b.len(), |n| i + n);
                gap_markers(source, i..end, &mut tokens.markers);
                i = end;
            }
            Some(b"/*") => {
                i += 2;
                let mut depth = 1usize;
                while i < b.len() && depth != 0 {
                    match b.get(i..i + 2) {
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
            _ => match b[i] {
                b'r' if (i == 0
                    || !matches!(b[i - 1], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | 128..=255)
                    || (matches!(b[i - 1], b'b' | b'c')
                        && (i < 2
                            || !matches!(b[i - 2], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | 128..=255)))) =>
                {
                    i = raw_end(b, i).unwrap_or(i + 1);
                }
                b'"' => {
                    i += 1;
                    while i < b.len() {
                        match b[i] {
                            b'\\' => i += 2,
                            b'"' => {
                                i += 1;
                                break;
                            }
                            _ => i += 1,
                        }
                    }
                }
                b'\'' => i = char_end(source, i).unwrap_or(i + 1),
                b'{' => {
                    tokens.opens.push(i);
                    i += 1;
                }
                b'}' => {
                    tokens.closes.push(i);
                    i += 1;
                }
                _ => i += 1,
            },
        }
    }
    tokens
}

pub(super) fn blank(buf: &mut [u8]) {
    for b in buf {
        if !matches!(*b, b'\r' | b'\n') {
            *b = b' ';
        }
    }
}

fn layout(source: &str) -> Option<(usize, usize, Vec<(usize, String)>)> {
    let tokens = scan(source);
    // Balanced-token inputs provide unambiguous top-level main bounds even
    // when a statement has a syntax error such as `let x = ;`.
    if let Ok(stream) = source.parse::<proc_macro2::TokenStream>() {
        use proc_macro2::{Delimiter, TokenTree};
        let mut fn_seen = false;
        let mut main_seen = false;
        for token in stream {
            match token {
                TokenTree::Ident(ref id) if id == "fn" => {
                    fn_seen = true;
                    main_seen = false;
                }
                TokenTree::Ident(id) if fn_seen && id == "main" => {
                    main_seen = true;
                    fn_seen = false;
                }
                TokenTree::Group(g) if main_seen && g.delimiter() == Delimiter::Brace => {
                    let start = g.span_open().byte_range().end;
                    let close = g.span_close().byte_range().start;
                    let nested: Vec<_> = g
                        .stream()
                        .into_iter()
                        .filter_map(|token| match token {
                            TokenTree::Group(group) => Some(group.span().byte_range()),
                            _ => None,
                        })
                        .collect();
                    let markers = tokens
                        .markers
                        .iter()
                        .filter(|&&(at, _)| {
                            start <= at
                                && at < close
                                && !nested.iter().any(|span| span.contains(&at))
                        })
                        .cloned()
                        .collect::<Vec<_>>();
                    return Some((start, close, markers));
                }
                _ => fn_seen = false,
            }
        }
    }

    // With unmatched delimiters, look for the existing main header and a
    // real closing brace such that blanking the body yields valid outer Rust.
    // Bound probes on large or unusually damaged input.
    let last = tokens.markers.last().map_or(source.len(), |(at, _)| *at);
    for &open in tokens
        .opens
        .iter()
        .filter(|&&at| {
            at < last
                && source[..at]
                    .rfind("fn")
                    .is_some_and(|before| source[before + 2..at].trim_start().starts_with("main"))
        })
        .take(32)
    {
        let prefix = format!("{}}}", &source[..open + 1]);
        let Ok(parsed) = syn::parse_file(&prefix) else {
            continue;
        };
        let skip = source.strip_prefix('\u{feff}').map_or(0, |_| 3)
            + parsed.shebang.as_ref().map_or(0, String::len);
        let is_main = parsed.items.iter().any(|item| {
            matches!(item, Item::Fn(f) if f.sig.ident == "main" &&
                f.block.brace_token.span.open().byte_range().start + skip == open)
        });
        if !is_main {
            continue;
        }
        // Prefer the first close that leaves a valid outer suffix. Looking
        // only at the last brace can silently swallow valid trailing helpers.
        let first = tokens
            .markers
            .iter()
            .find(|&&(at, _)| at > open)
            .map_or(open, |(at, _)| *at);
        for &close in tokens.closes.iter().filter(|&&at| at > first).take(128) {
            let suffix = source[close + 1..].trim();
            if !suffix.is_empty() && syn::parse_file(suffix).is_err() {
                continue;
            }
            let mut skeleton = source.as_bytes().to_vec();
            blank(&mut skeleton[open + 1..close]);
            if syn::parse_file(&String::from_utf8(skeleton).ok()?).is_ok() {
                let markers = tokens
                    .markers
                    .into_iter()
                    .filter(|&(at, _)| open < at && at < close)
                    .collect();
                return Some((open + 1, close, markers));
            }
        }
    }
    None
}

pub(super) fn recover(source: String, error: String) -> Result<Notebook, String> {
    let (open, close, mut markers) = layout(&source).ok_or(error)?;
    // Don't create a phantom preamble for whitespace before the first marker.
    if markers
        .first()
        .is_none_or(|(at, _)| !source[open..*at].trim().is_empty())
    {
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
    Ok(Notebook {
        #[cfg(test)]
        source,
        open_brace: open,
        close_brace: close,
        cells,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_cells_do_not_consume_trailing_helpers() {
        let text = "fn main() {\n// %% ok\nhelper();\n// %% broken\nlet a = {\n}\nfn helper() {}\n";
        let (open, close, markers) = layout(text).unwrap();
        assert_eq!(markers.len(), 2);
        assert_eq!(&text[..open], "fn main() {");
        assert!(text[close..].starts_with("}\nfn helper()"));
    }

    #[test]
    fn balanced_recovery_ignores_markers_inside_literals_and_nested_blocks() {
        let source = r###"fn main() {
    // %% valid
    let raw = br#"quote "
    // %% ignored raw string
"#;
    let _ = b'\'';
    if true {
        // %% ignored nested block
    }
    // %% malformed
    let x = ;
}"###;
        let (_, _, markers) = layout(source).unwrap();
        assert_eq!(
            markers
                .iter()
                .map(|(_, name)| name.as_str())
                .collect::<Vec<_>>(),
            ["valid", "malformed"]
        );
    }
}
