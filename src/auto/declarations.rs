//! Separate module declarations from statements without changing the notebook.
use super::plan::GeneratedCell;
use std::{collections::BTreeMap, fmt::Write};
use syn::{spanned::Spanned, Fields, ImplItem, Item, Stmt, Visibility};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Declaration {
    pub source: String,
    pub line: usize,
}

fn expose(
    vis: &Visibility,
    token: proc_macro2::Span,
    insertions: &mut Vec<usize>,
) -> Result<(), &'static str> {
    match vis {
        Visibility::Inherited => insertions.push(token.byte_range().start - 2),
        Visibility::Public(_) => (),
        Visibility::Restricted(_) => {
            return Err("restricted visibility is not supported on inline notebook declarations")
        }
    }
    Ok(())
}

fn public_item(item: &Item, insertions: &mut Vec<usize>) -> Result<(), &'static str> {
    macro_rules! expose {
        ($item:ident, $token:ident) => {
            expose(&$item.vis, $item.$token.span(), insertions)?
        };
    }
    match item {
        Item::Use(x) => expose!(x, use_token),
        Item::Const(x) => expose!(x, const_token),
        Item::Static(x) => expose!(x, static_token),
        Item::Type(x) => expose!(x, type_token),
        Item::Fn(x) => expose!(x, sig),
        Item::Trait(x) => expose(
            &x.vis,
            x.unsafety.map_or(x.trait_token.span(), |t| t.span()),
            insertions,
        )?,
        Item::Enum(x) => expose!(x, enum_token),
        Item::Struct(x) => {
            expose!(x, struct_token);
            if !matches!(x.fields, Fields::Unit) {
                for field in &x.fields {
                    let token = field
                        .ident
                        .as_ref()
                        .map_or_else(|| field.ty.span(), syn::Ident::span);
                    expose(&field.vis, token, insertions)?;
                }
            }
        }
        Item::Impl(x) => {
            if x.trait_.is_none() {
                for item in &x.items {
                    match item {
                        ImplItem::Fn(x) => expose!(x, sig),
                        ImplItem::Const(x) => expose!(x, const_token),
                        ImplItem::Macro(_) => return Err("macro-generated inherent members are not yet supported in inline declarations"),
                        _ => (),
                    }
                }
            }
        }
        _ => return Err(
            "this inline Rust item is not supported; move it outside main or into a Cargo library",
        ),
    }
    Ok(())
}

/// syn parsed `{\nCELL\n}`, so its byte offsets include a two-byte prefix.
pub(super) fn split(
    code: &str,
    statements: &[Stmt],
) -> Result<(String, Option<String>), &'static str> {
    if !statements.iter().any(|s| matches!(s, Stmt::Item(_))) {
        return Ok((code.to_owned(), None));
    }
    let mut executable = code.as_bytes().to_vec();
    let mut definitions = code.as_bytes().to_vec();
    blank(&mut definitions);
    let mut insertions = Vec::new();
    for statement in statements {
        if let Stmt::Item(item) = statement {
            let r = item.span().byte_range();
            let r = r.start - 2..r.end - 2;
            definitions[r.clone()].copy_from_slice(&executable[r.clone()]);
            blank(&mut executable[r]);
            public_item(item, &mut insertions)?;
        }
    }
    let mut definitions = String::from_utf8(definitions).expect("offsets are token boundaries");
    for pos in insertions.into_iter().rev() {
        definitions.insert_str(pos, "pub ");
    }
    Ok((
        String::from_utf8(executable).expect("offsets are token boundaries"),
        Some(definitions),
    ))
}

fn blank(bytes: &mut [u8]) {
    for b in bytes {
        if !matches!(b, b'\r' | b'\n') {
            *b = b' ';
        }
    }
}

// Import context from the original module; never duplicate top-level
// user-defined statics or Rust types in the declarations library.
pub(super) fn import_context(shared: &str) -> Result<String, String> {
    let parsed = syn::parse_file(shared).map_err(|e| e.to_string())?;
    let skip = shared.strip_prefix('\u{feff}').map_or(0, |_| 3)
        + parsed.shebang.as_ref().map_or(0, String::len);
    let mut context = shared.as_bytes().to_vec();
    blank(&mut context);
    for item in &parsed.items {
        if matches!(item, Item::Use(_) | Item::ExternCrate(_)) {
            let span = item.span().byte_range();
            let range = span.start + skip..span.end + skip;
            context[range.clone()].copy_from_slice(&shared.as_bytes()[range]);
        }
    }
    String::from_utf8(context).map_err(|e| e.to_string())
}

pub(super) fn module(
    shared: &str,
    cells: &BTreeMap<usize, Declaration>,
) -> (String, Vec<GeneratedCell>) {
    let mut text = shared.to_owned();
    // Use a child module so a cell import/declaration can shadow an item
    // outside main, as it does in an ordinary .rs program.
    text.push_str("\n#[allow(unused_imports)]\nuse __wb_env::__deps::*;\n#[allow(unused_imports)]\nmod __wb_inline {\nuse super::*;\n");
    let mut mappings = Vec::new();
    let mut start = text.bytes().filter(|&b| b == b'\n').count() + 1;
    for (&cell, decl) in cells {
        let lines = decl.source.lines().count();
        writeln!(text, "{}", decl.source).unwrap();
        let end = start + decl.source.bytes().filter(|&b| b == b'\n').count() + 1;
        mappings.push(GeneratedCell::new(
            cell, start, start, end, decl.line, lines,
        ));
        start = end;
    }
    text.push_str("}\npub use __wb_inline::*;\n");
    (text, mappings)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_imports_are_copied_from_the_source_outside_main() {
        let text = "use std::io::Read;\nstatic COUNT: u32 = 1;\n";
        let context = import_context(text).unwrap();
        assert_eq!(text.lines().count(), context.lines().count());
        assert!(context.contains("use std::io::Read;"));
        assert!(!context.contains("COUNT"));
    }

    #[test]
    fn splits_only_outer_items_and_preserves_line_count() {
        let text = "// café\nuse std::fmt::Display;\nstruct Café(u32);\nimpl Café { fn val(&self)->u32{self.0} }\nlet x = { struct Local; Café(42) };\n";
        let block: syn::Block = syn::parse_str(&format!("{{\n{text}\n}}")).unwrap();
        let (run, defs) = split(text, &block.stmts).unwrap();
        let defs = defs.unwrap();
        assert_eq!(run.len(), text.len());
        assert_eq!(defs.lines().count(), text.lines().count());
        assert!(defs.contains("pub struct Café(pub u32);"));
        assert!(defs.contains("pub fn val"));
        assert!(run.contains("struct Local"));
        assert!(!defs.contains("Local"));
    }
}
