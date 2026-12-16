use crate::notebook::Notebook;
use proc_macro2::{TokenStream, TokenTree};
use std::collections::{BTreeMap, BTreeSet};
use syn::{spanned::Spanned, visit::Visit, Expr, Item, LitStr, Pat, Stmt};

#[derive(Debug)]
pub struct Cell {
    pub label: String,
    pub line: usize,
    pub code: String,
    pub markdown: Option<String>,
    pub parse_error: Option<String>,
    pub edit_from: usize,
    pub edit_to: usize,
    pub inputs: BTreeMap<usize, BTreeSet<String>>,
    pub exports: BTreeSet<String>,
}

pub struct Plan {
    pub cells: Vec<Cell>,
    pub original: String,
    pub shared: String,
    pub shared_key: String,
}

fn names(pat: &Pat) -> BTreeSet<String> {
    #[derive(Default)]
    struct Names(BTreeSet<String>);
    impl<'ast> Visit<'ast> for Names {
        fn visit_pat_ident(&mut self, p: &'ast syn::PatIdent) {
            self.0.insert(p.ident.to_string());
            syn::visit::visit_pat_ident(self, p);
        }
    }
    let mut found = Names::default();
    found.visit_pat(pat);
    found.0
}

#[derive(Default)]
struct Uses {
    scopes: Vec<BTreeSet<String>>,
    reads: BTreeSet<String>,
    early_return: bool,
    unsupported: Option<String>,
    defer_return: usize,
}

impl Uses {
    fn read(&mut self, name: String) {
        if !self.scopes.iter().any(|scope| scope.contains(&name)) {
            self.reads.insert(name);
        }
    }

    fn statements(&mut self, stmts: &[Stmt], initial: BTreeSet<String>) {
        self.scopes.push(initial);
        for stmt in stmts {
            if let Stmt::Local(local) = stmt {
                if let Some(init) = &local.init {
                    self.visit_expr(&init.expr);
                    if let Some((_, diverge)) = &init.diverge {
                        self.visit_expr(diverge);
                    }
                }
                self.scopes.last_mut().unwrap().extend(names(&local.pat));
            } else {
                self.visit_stmt(stmt);
            }
        }
        self.scopes.pop();
    }

    fn format_string(&mut self, lit: &str) {
        let mut chars = lit.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '{' {
                continue;
            }
            if chars.peek() == Some(&'{') {
                chars.next();
                continue;
            }
            let mut field = String::new();
            let mut depth = 1usize;
            for ch in chars.by_ref() {
                if ch == '{' {
                    depth += 1;
                }
                if ch == '}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                field.push(ch);
            }
            let (head, spec) = field.split_once(':').unwrap_or((&field, ""));
            let head = head.trim();
            if head.starts_with(|c: char| c == '_' || c.is_alphabetic()) {
                self.read(head.to_owned());
            }
            for word in spec
                .split_inclusive('$')
                .filter_map(|w| w.strip_suffix('$'))
            {
                let id = word
                    .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                if id.starts_with(|c: char| c == '_' || c.is_alphabetic()) {
                    self.read(id.to_owned());
                }
            }
        }
    }

    fn macro_tokens(&mut self, tokens: TokenStream, formatting: bool, named: &BTreeSet<String>) {
        for token in tokens {
            match token {
                TokenTree::Ident(id) if !named.contains(&id.to_string()) => {
                    self.read(id.to_string())
                }
                TokenTree::Group(group) => self.macro_tokens(group.stream(), formatting, named),
                TokenTree::Literal(lit) if formatting => {
                    if let Ok(s) = syn::parse_str::<LitStr>(&lit.to_string()) {
                        self.format_string(&s.value());
                    }
                }
                _ => {}
            }
        }
    }

    fn condition_names(expr: &Expr) -> BTreeSet<String> {
        match expr {
            Expr::Let(e) => names(&e.pat),
            Expr::Binary(e) if matches!(e.op, syn::BinOp::And(_)) => {
                let mut set = Self::condition_names(&e.left);
                set.extend(Self::condition_names(&e.right));
                set
            }
            _ => BTreeSet::new(),
        }
    }
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        if let Some(id) = node.path.get_ident() {
            self.read(id.to_string());
        }
    }

    fn visit_block(&mut self, node: &'ast syn::Block) {
        self.statements(&node.stmts, BTreeSet::new());
    }

    fn visit_expr_closure(&mut self, node: &'ast syn::ExprClosure) {
        self.scopes
            .push(node.inputs.iter().flat_map(names).collect());
        self.defer_return += 1;
        self.visit_expr(&node.body);
        self.defer_return -= 1;
        self.scopes.pop();
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        self.scopes.push(names(&arm.pat));
        if let Some((_, guard)) = &arm.guard {
            self.visit_expr(guard);
        }
        self.visit_expr(&arm.body);
        self.scopes.pop();
    }

    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.visit_expr(&node.expr);
        self.statements(&node.body.stmts, names(&node.pat));
    }

    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        self.visit_expr(&node.cond);
        self.statements(&node.then_branch.stmts, Self::condition_names(&node.cond));
        if let Some((_, branch)) = &node.else_branch {
            self.visit_expr(branch);
        }
    }

    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.visit_expr(&node.cond);
        self.statements(&node.body.stmts, Self::condition_names(&node.cond));
    }

    fn visit_expr_return(&mut self, node: &'ast syn::ExprReturn) {
        if self.defer_return == 0 {
            self.early_return = true;
        }
        syn::visit::visit_expr_return(self, node);
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        let last = node
            .path
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_default();
        if matches!(
            last.as_str(),
            "line"
                | "column"
                | "file"
                | "module_path"
                | "include"
                | "include_str"
                | "include_bytes"
        ) {
            self.unsupported = Some(last.clone());
        }
        let formatting = matches!(
            last.as_str(),
            "format"
                | "format_args"
                | "print"
                | "println"
                | "eprint"
                | "eprintln"
                | "write"
                | "writeln"
                | "panic"
                | "assert"
                | "assert_eq"
                | "assert_ne"
        );
        self.macro_tokens(node.tokens.clone(), formatting, &BTreeSet::new());
    }
}

impl Plan {
    pub fn parse(source: String) -> Result<Self, String> {
        let layout = Notebook::parse(source.clone())?;
        let file = syn::parse_file(&layout.skeleton(&source)).map_err(|e| e.to_string())?;
        let main = file
            .items
            .iter()
            .find_map(|i| match i {
                Item::Fn(f) if f.sig.ident == "main" => Some(f),
                _ => None,
            })
            .ok_or("Expected fn main")?;
        if !main.sig.inputs.is_empty()
            || main.sig.asyncness.is_some()
            || main.sig.unsafety.is_some()
            || !main.attrs.is_empty()
            || !main.sig.generics.params.is_empty()
        {
            return Err("Use a plain top-level fn main() without attributes. Put shared items outside main.".into());
        }
        let skip = source.strip_prefix('\u{feff}').map_or(0, |_| 3)
            + file.shebang.as_ref().map_or(0, String::len);
        let range = main.span().byte_range();
        let range = (range.start + skip)..(range.end + skip);
        let mut shared = source[..range.start].to_owned();
        // Blank the original main without changing locations of shared items.
        shared.extend(source.as_bytes()[range.clone()].iter().map(|&b| match b {
            b'\n' => '\n',
            b'\r' => '\r',
            _ => ' ',
        }));
        shared.push_str(&source[range.end..]);
        let mut cells: Vec<Cell> = Vec::new();
        let mut upstream = BTreeMap::new();
        for (i, slot) in layout.cells.iter().enumerate() {
            let code = &source[slot.start..slot.end];
            let md_label = crate::notebook_edit::markdown_label(&slot.label);
            let mut parse_error = None;
            let markdown = if md_label.is_some() {
                match crate::notebook_edit::markdown(code) {
                    Ok(rendered) => Some(rendered),
                    Err(error) => {
                        parse_error =
                            Some(format!("Cell {} at line {}: {error}", i + 1, slot.line));
                        Some(String::new())
                    }
                }
            } else {
                None
            };
            let statements = if md_label.is_some() {
                Vec::new()
            } else {
                match syn::parse_str::<syn::Block>(&format!("{{\n{code}\n}}")) {
                    Ok(block) => block.stmts,
                    Err(error) => {
                        let first_code = code
                            .lines()
                            .position(|text| {
                                let trimmed = text.trim();
                                !trimmed.is_empty() && !trimmed.starts_with("//")
                            })
                            .unwrap_or_default();
                        let line = slot.line
                            + error
                                .span()
                                .start()
                                .line
                                .saturating_sub(2)
                                .max(first_code)
                                .min(code.lines().count().saturating_sub(1));
                        parse_error = Some(format!(
                            "Rust syntax in cell {} at line {line}: {error}",
                            i + 1
                        ));
                        Vec::new()
                    }
                }
            };
            if statements.iter().any(|stmt| matches!(stmt, Stmt::Item(_))) {
                parse_error = Some(format!(
                    "Cell {}: move helper items and imports outside main",
                    i + 1
                ));
            }
            let mut visitor = Uses::default();
            visitor.statements(&statements, BTreeSet::new());
            if let Some(name) = visitor.unsupported {
                parse_error = Some(format!("Cell {}: {name}! depends on the original source location; use a shared helper or an explicit path", i+1));
            }
            if visitor.early_return {
                parse_error = Some(format!(
                    "Cell {}: an early return from main cannot be split into independent cells",
                    i + 1
                ));
            }
            let mut inputs: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
            for name in visitor.reads {
                if let Some(&owner) = upstream.get(&name) {
                    let owner: usize = owner;
                    cells[owner].exports.insert(name.clone());
                    inputs.entry(owner).or_default().insert(name);
                }
            }
            for stmt in &statements {
                if let Stmt::Local(local) = stmt {
                    for name in names(&local.pat) {
                        upstream.insert(name, i);
                    }
                }
            }
            if parse_error.is_some() && statements.is_empty() && md_label.is_none() {
                // Invalid initializers may still give the dependency graph a
                // usable binding name, e.g. `let x = ;` or `let x = (`.
                for name in recover_bindings(code) {
                    upstream.insert(name, i);
                }
            }
            let start_body = if code.trim_start().starts_with("// %%") {
                slot.start + code.find('\n').map_or(code.len(), |pos| pos + 1)
            } else {
                slot.start
            };
            cells.push(Cell {
                edit_from: source[..start_body].encode_utf16().count(),
                edit_to: source[..slot.end].encode_utf16().count(),
                markdown,
                parse_error,
                label: if let Some(label) = md_label {
                    if label.is_empty() {
                        "Markdown".to_owned()
                    } else {
                        label.to_owned()
                    }
                } else if slot.label.is_empty() {
                    format!("Cell {}", i + 1)
                } else {
                    slot.label.clone()
                },
                line: slot.line,
                code: code.to_owned(),
                inputs,
                exports: BTreeSet::new(),
            });
        }
        let shared_key = format!("{}\0{}", &source[..range.start], &source[range.end..]);
        Ok(Self {
            cells,
            original: source,
            shared,
            shared_key,
        })
    }

    pub fn order(&self, i: usize) -> Vec<usize> {
        fn visit(plan: &Plan, i: usize, seen: &mut BTreeSet<usize>, result: &mut Vec<usize>) {
            if seen.insert(i) {
                for &j in plan.cells[i].inputs.keys() {
                    visit(plan, j, seen, result);
                }
                result.push(i);
            }
        }
        let mut order = vec![];
        visit(self, i, &mut BTreeSet::new(), &mut order);
        order.sort_unstable();
        order
    }

    pub fn generate(
        &self,
        kernel: bool,
        schemas: &BTreeMap<usize, BTreeSet<String>>,
    ) -> (String, Vec<GeneratedCell>) {
        use std::fmt::Write;
        let mut out = self.shared.clone();
        let mut mapping = Vec::new();
        let helper = include_str!("worker_header.inc");
        if kernel {
            out.push_str(
                &helper
                    .replace("::serde::", "::__rnb_transport::serde::")
                    .replace("::serde_json::", "::__rnb_transport::serde_json::"),
            );
        } else {
            out.push_str(helper);
        }
        for (&i, fields) in schemas {
            let cell = &self.cells[i];
            let start = out.bytes().filter(|&b| b == b'\n').count() + 1;
            writeln!(out, "    let __rnb_v3_cell_{i} = |__rnb_v3_root: &std::path::Path| -> Result<_,__RnbV3Error> {{").unwrap();
            for (&j, used) in &cell.inputs {
                let import = out.bytes().filter(|&b| b == b'\n').count() + 1;
                // The transport type at this generated line comes from the
                // producer. Prefer its cell for serialization diagnostics.
                mapping.push(GeneratedCell {
                    cell: j,
                    start: import,
                    body: import,
                    end: import + 1,
                    original: self.cells[j].line,
                    body_lines: 0,
                });
                let pat = schemas[&j]
                    .iter()
                    .map(|name| {
                        if used.contains(name) {
                            name.as_str()
                        } else {
                            "_"
                        }
                    })
                    .map(|name| format!("{name},"))
                    .collect::<String>();
                writeln!(
                    out,
                    "        let ({pat}) = __rnb_v3_read(__rnb_v3_root,{j},&__rnb_v3_cell_{j})?;"
                )
                .unwrap();
            }
            // A standalone block expression can be a statement without a
            // semicolon. Add one at the wrapper boundary to discard its value.
            let body = out.bytes().filter(|&b| b == b'\n').count() + 1;
            out.push_str(&cell.code);
            out.push_str("\n        ;\n");
            let fields = fields.iter().map(|n| format!("{n},")).collect::<String>();
            writeln!(out, "        Ok(({fields}))\n    }};").unwrap();
            let end = out.bytes().filter(|&b| b == b'\n').count() + 1;
            mapping.push(GeneratedCell {
                cell: i,
                start,
                body,
                end,
                original: cell.line,
                body_lines: cell.code.lines().count(),
            });
        }
        out.push_str("    match __rnb_v3_index {\n");
        for &i in schemas.keys() {
            let at = out.bytes().filter(|&b| b == b'\n').count() + 1;
            writeln!(
                out,
                "        {i} => __rnb_v3_save(&__rnb_v3_root,{i},&__rnb_v3_cell_{i}),"
            )
            .unwrap();
            mapping.push(GeneratedCell {
                cell: i,
                start: at,
                body: at,
                end: at + 1,
                original: self.cells[i].line,
                body_lines: 0,
            });
        }
        out.push_str("        _ => Err(\"invalid cell index\".into()),\n    }\n}\n");
        (out, mapping)
    }
}

pub struct GeneratedCell {
    pub cell: usize,
    pub start: usize,
    body: usize,
    pub end: usize,
    original: usize,
    body_lines: usize,
}

impl GeneratedCell {
    pub(super) fn new(
        cell: usize,
        start: usize,
        body: usize,
        end: usize,
        original: usize,
        body_lines: usize,
    ) -> Self {
        Self {
            cell,
            start,
            body,
            end,
            original,
            body_lines,
        }
    }

    pub fn contains_body_line(&self, line: usize) -> bool {
        self.body <= line && line < self.body + self.body_lines
    }

    pub fn original_line(&self, line: usize) -> usize {
        self.original
            + line
                .saturating_sub(self.body)
                .min(self.body_lines.saturating_sub(1))
    }
}

fn recover_bindings(code: &str) -> BTreeSet<String> {
    code.lines()
        .filter_map(|line| {
            let line = line.trim_start().strip_prefix("let ")?;
            let (lhs, _) = line.split_once('=')?;
            syn::parse_str::<Stmt>(&format!("let {lhs};")).ok()
        })
        .filter_map(|stmt| match stmt {
            Stmt::Local(local) => Some(names(&local.pat)),
            _ => None,
        })
        .flatten()
        .collect()
}
