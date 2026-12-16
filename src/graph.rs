use quote::ToTokens;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};
use syn::{spanned::Spanned, visit::Visit, FnArg, Item, Pat, ReturnType, Type};

#[derive(Debug)]
pub struct Cell {
    pub id: String,
    pub function: String,
    pub deps: Vec<String>,
    pub output: String,
    pub range: Range<usize>,
}

// A cell result must enter via a named argument, not via a hidden call.
// This catches ordinary direct calls/paths; aliases and macro expansion are
// not statically resolved by this small runner.
struct HiddenCellUse<'a> {
    index: &'a HashMap<String, usize>,
    found: Option<String>,
}

impl<'ast> Visit<'ast> for HiddenCellUse<'_> {
    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        if let Some(seg) = node.path.segments.last() {
            let name = seg.ident.to_string();
            if name
                .strip_prefix("cell_")
                .is_some_and(|id| self.index.contains_key(id))
            {
                self.found = Some(name);
            }
        }
        syn::visit::visit_expr_path(self, node);
    }
}

pub struct Graph {
    pub source: String,
    pub cells: Vec<Cell>,
    index: HashMap<String, usize>,
    main: Range<usize>,
    pub shared_source: String,
}

impl Graph {
    pub fn parse(source: String) -> Result<Option<Self>, String> {
        let file = syn::parse_file(&source)
            .map_err(|e| format!("Notebook syntax at line {}: {e}", e.span().start().line))?;
        let offset = source.strip_prefix('\u{feff}').map_or(0, |_| 3)
            + file.shebang.as_ref().map_or(0, String::len);
        let mut mains = vec![];
        let mut cells = vec![];
        for item in &file.items {
            let Item::Fn(f) = item else { continue };
            let span = f.span().byte_range();
            let range = offset + span.start..offset + span.end;
            let name = f.sig.ident.to_string();
            if name == "main" {
                mains.push(range);
                continue;
            }
            let Some(id) = name.strip_prefix("cell_") else {
                continue;
            };
            if id.is_empty()
                || !id.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                return Err(format!("Cell identifier must use lowercase ASCII letters, digits and underscores: {name}"));
            }
            if f.sig.asyncness.is_some()
                || f.sig.unsafety.is_some()
                || f.sig.abi.is_some()
                || !f.sig.generics.params.is_empty()
                || f.sig.variadic.is_some()
            {
                return Err(format!(
                    "{name}: use a synchronous, safe, non-generic Rust function"
                ));
            }
            let mut deps = vec![];
            for input in &f.sig.inputs {
                let FnArg::Typed(arg) = input else {
                    return Err(format!("{name}: expected a named input"));
                };
                let Pat::Ident(pat) = arg.pat.as_ref() else {
                    return Err(format!(
                        "{name}: use a simple parameter named after its upstream cell"
                    ));
                };
                if pat.subpat.is_some()
                    || pat.by_ref.is_some()
                    || matches!(arg.ty.as_ref(), Type::Reference(_) | Type::ImplTrait(_))
                {
                    return Err(format!(
                        "{name}: use an owned, concrete input type for {}",
                        pat.ident
                    ));
                }
                deps.push(pat.ident.to_string());
            }
            let output = match &f.sig.output {
                ReturnType::Default => "()".to_owned(),
                ReturnType::Type(_, ty)
                    if matches!(
                        ty.as_ref(),
                        Type::ImplTrait(_) | Type::Reference(_) | Type::Never(_)
                    ) =>
                {
                    return Err(format!(
                        "{name}: return an owned, concrete JSON-compatible type"
                    ));
                }
                ReturnType::Type(_, ty) => ty.to_token_stream().to_string(),
            };
            cells.push(Cell {
                id: id.to_owned(),
                function: name,
                deps,
                output,
                range,
            });
        }
        if cells.is_empty() {
            return Ok(None);
        }
        if mains.len() != 1 {
            return Err("Expected exactly one ordinary top-level fn main".into());
        }
        let main = mains.remove(0);
        let mut index = HashMap::new();
        for (i, cell) in cells.iter().enumerate() {
            if index.insert(cell.id.clone(), i).is_some() {
                return Err(format!("Duplicate cell: {}", cell.id));
            }
        }
        let mut check = HiddenCellUse {
            index: &index,
            found: None,
        };
        for item in &file.items {
            if matches!(item, Item::Fn(f) if f.sig.ident == "main") {
                continue;
            }
            check.visit_item(item);
        }
        if let Some(hidden) = check.found {
            return Err(format!("Hidden cell reference {hidden}; pass its result as a named argument instead (standalone main may call cells)"));
        }
        let mut ranges: Vec<_> = cells
            .iter()
            .map(|c| c.range.clone())
            .chain([main.clone()])
            .collect();
        ranges.sort_by_key(|r| r.start);
        let mut shared_source = String::new();
        let mut start = 0;
        for r in &ranges {
            // Keep a separator to prevent accidental concatenation in the cache key.
            shared_source.push_str(source.get(start..r.start).ok_or("Invalid parser span")?);
            shared_source.push('\0');
            start = r.end;
        }
        shared_source.push_str(source.get(start..).ok_or("Invalid parser span")?);
        let graph = Self {
            source,
            cells,
            index,
            main,
            shared_source,
        };
        let mut visited = HashSet::new();
        for i in 0..graph.cells.len() {
            graph.visit(i, &mut visited, &mut Vec::new(), &mut Vec::new())?;
        }
        Ok(Some(graph))
    }

    pub fn resolve(&self, key: &str) -> Result<usize, String> {
        if let Some(&i) = self.index.get(key) {
            return Ok(i);
        }
        if let Some(i) = key.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) {
            if i < self.cells.len() {
                return Ok(i);
            }
        }
        Err(format!(
            "Unknown cell {key:?}; use cells to list names and numbers"
        ))
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    fn visit(
        &self,
        i: usize,
        done: &mut HashSet<usize>,
        stack: &mut Vec<usize>,
        order: &mut Vec<usize>,
    ) -> Result<(), String> {
        if done.contains(&i) {
            return Ok(());
        }
        if stack.contains(&i) {
            let chain = stack
                .iter()
                .chain([&i])
                .map(|&j| self.cells[j].id.as_str())
                .collect::<Vec<_>>()
                .join(" -> ");
            return Err(format!("Dependency cycle: {chain}"));
        }
        let cell = &self.cells[i];
        stack.push(i);
        for dep in &cell.deps {
            let j = self
                .by_id(dep)
                .ok_or_else(|| format!("{} depends on missing cell {dep}", cell.id))?;
            self.visit(j, done, stack, order)?;
        }
        stack.pop();
        done.insert(i);
        order.push(i);
        Ok(())
    }

    pub fn plan(&self, i: usize) -> Vec<usize> {
        let mut order = Vec::new();
        self.visit(i, &mut HashSet::new(), &mut Vec::new(), &mut order)
            .expect("validated graph");
        order
    }

    pub fn worker_source(&self) -> String {
        let mut source = self.source.as_bytes().to_vec();
        for b in &mut source[self.main.clone()] {
            if !matches!(*b, b'\r' | b'\n') {
                *b = b' ';
            }
        }
        let mut source = String::from_utf8(source).expect("full UTF-8 span");
        source.push_str(
            r#"
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut __rnb_args = std::env::args_os().skip(1);
    let __rnb_mode = __rnb_args.next().ok_or("missing mode")?;
    let __rnb_cell = __rnb_args.next().ok_or("missing cell")?;
    let __rnb_input = __rnb_args.next().ok_or("missing input")?;
    let __rnb_output = __rnb_args.next().ok_or("missing output")?;
    let __rnb_bytes = std::fs::read(__rnb_input)?;
    let __rnb_result = match __rnb_cell.to_str().ok_or("invalid cell id")? {
"#,
        );
        for cell in &self.cells {
            // Single-element tuples need a trailing comma, and an empty tuple
            // is encoded as null. Both components use the same representation.
            let mut args = String::from("(");
            for i in 0..cell.deps.len() {
                args.push_str(&format!("__rnb_dep_{i},"));
            }
            args.push(')');
            let values = (0..cell.deps.len())
                .map(|i| format!("__rnb_dep_{i}"))
                .collect::<Vec<_>>()
                .join(",");
            let mut inputs = String::from("(");
            for dep in &cell.deps {
                let upstream = &self.cells[self.by_id(dep).expect("validated dep")];
                inputs.push_str(&upstream.output);
                inputs.push(',');
            }
            inputs.push(')');
            let (name, ty, id) = (&cell.function, &cell.output, &cell.id);
            source.push_str(&format!(
                r#"
        {id:?} => {{
            if __rnb_mode == "validate" {{
                let _: {ty} = ::serde_json::from_slice(&__rnb_bytes)?;
                __rnb_bytes
            }} else {{
                let {args}: {inputs} = ::serde_json::from_slice(&__rnb_bytes)?;
                let __rnb_value = {name}({values});
                let __rnb_serialized = ::serde_json::to_vec(&__rnb_value)?;
                let _: {ty} = ::serde_json::from_slice(&__rnb_serialized)?;
                __rnb_serialized
            }}
        }}
"#
            ));
        }
        source.push_str(
            r#"
        _ => return Err("unknown cell".into()),
    };
    std::fs::write(__rnb_output, __rnb_result)?;
    Ok(())
}
"#,
        );
        source
    }
}
