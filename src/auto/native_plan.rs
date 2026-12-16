//! Native cell codegen. Witness closures type-check producer bodies but are
//! never called; the selected cell is the only closure invoked by the entry.
use super::plan::{GeneratedCell, Plan};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use syn::{spanned::Spanned, visit::Visit, Expr, Pat, Stmt};

const HEADER: &str = r#"
#[allow(unused_imports)]
use __wb_env::__deps::*;
type __WbError = ::std::boxed::Box<dyn ::std::error::Error>;

// Loans own disjoint heap boxes outside the state map. This keeps Rust
// references stable when borrowing several inputs and restores slots even
// if evaluation returns an error or panics during a trusted cell.
struct __WbLoan {
    state: *mut __wb_env::State,
    key: usize,
    held: Option<__wb_env::Erased>,
}
impl __WbLoan {
    fn new(state: *mut __wb_env::State, key: usize) -> ::std::result::Result<Self, __WbError> {
        let held = unsafe { (&mut *state).take(key) };
        if held.is_none() {
            return Err(format!("Cell {} is missing or stale. Run it first.", key+1).into());
        }
        Ok(Self { state, key, held })
    }
    fn get<T: 'static, F>(
        &mut self,
        _: &F,
    ) -> ::std::result::Result<&mut T, __WbError>
    where F: ::std::ops::Fn(*mut __wb_env::State) -> ::std::result::Result<T, __WbError>
    {
        self.held.as_mut().and_then(|v| v.downcast_mut()).ok_or_else(|| {
            format!("Cell {} has incompatible native types. If inline definitions changed, rerun the producer to recreate its values. Otherwise, give ambiguous producer bindings an explicit type (for example, 2usize).", self.key+1).into()
        })
    }
}
impl Drop for __WbLoan {
    fn drop(&mut self) {
        if let Some(value) = self.held.take() {
            unsafe { (&mut *self.state).put(self.key, value); }
        }
    }
}
"#;

#[derive(Default)]
struct Names(BTreeMap<String, bool>);
impl<'ast> Visit<'ast> for Names {
    fn visit_pat_ident(&mut self, node: &'ast syn::PatIdent) {
        self.0
            .insert(node.ident.to_string(), node.mutability.is_some());
        syn::visit::visit_pat_ident(self, node);
    }
}

fn bindings(pat: &Pat) -> BTreeMap<String, bool> {
    let mut names = Names::default();
    names.visit_pat(pat);
    names.0
}

struct Places<'a> {
    imported: &'a BTreeSet<String>,
    scopes: Vec<BTreeSet<String>>,
    replacements: Vec<(usize, usize, String)>,
}

impl Places<'_> {
    fn imported(&self, name: &str) -> bool {
        self.imported.contains(name) && !self.scopes.iter().any(|s| s.contains(name))
    }
    fn replace(&mut self, span: proc_macro2::Span, text: String) {
        let r = span.byte_range();
        self.replacements.push((r.start, r.end, text));
    }
    fn block(&mut self, block: &syn::Block, locals: BTreeSet<String>) {
        self.scopes.push(locals);
        for stmt in &block.stmts {
            if let Stmt::Local(local) = stmt {
                if let Some(init) = &local.init {
                    self.visit_expr(&init.expr);
                    if let Some((_, diverge)) = &init.diverge {
                        self.visit_expr(diverge);
                    }
                }
                self.scopes
                    .last_mut()
                    .unwrap()
                    .extend(bindings(&local.pat).into_keys());
            } else {
                self.visit_stmt(stmt);
            }
        }
        self.scopes.pop();
    }
    fn condition_names(node: &Expr) -> BTreeSet<String> {
        match node {
            Expr::Let(n) => bindings(&n.pat).into_keys().collect(),
            Expr::Binary(n) if matches!(n.op, syn::BinOp::And(_)) => {
                let mut names = Self::condition_names(&n.left);
                names.extend(Self::condition_names(&n.right));
                names
            }
            _ => BTreeSet::new(),
        }
    }
}

impl<'ast> Visit<'ast> for Places<'_> {
    fn visit_expr_path(&mut self, node: &'ast syn::ExprPath) {
        if let Some(id) = node.path.get_ident() {
            let name = id.to_string();
            if self.imported(&name) {
                self.replace(id.span(), format!("(*{name})"));
            }
        }
    }
    fn visit_field_value(&mut self, node: &'ast syn::FieldValue) {
        if node.colon_token.is_none() {
            if let syn::Member::Named(id) = &node.member {
                let name = id.to_string();
                if self.imported(&name) {
                    self.replace(id.span(), format!("{name}: (*{name})"));
                    return;
                }
            }
        }
        self.visit_expr(&node.expr);
    }
    fn visit_block(&mut self, node: &'ast syn::Block) {
        self.block(node, BTreeSet::new());
    }
    fn visit_expr_closure(&mut self, node: &'ast syn::ExprClosure) {
        self.scopes.push(
            node.inputs
                .iter()
                .flat_map(|p| bindings(p).into_keys())
                .collect(),
        );
        self.visit_expr(&node.body);
        self.scopes.pop();
    }
    fn visit_expr_for_loop(&mut self, node: &'ast syn::ExprForLoop) {
        self.visit_expr(&node.expr);
        self.block(&node.body, bindings(&node.pat).into_keys().collect());
    }
    fn visit_expr_if(&mut self, node: &'ast syn::ExprIf) {
        self.visit_expr(&node.cond);
        self.block(&node.then_branch, Self::condition_names(&node.cond));
        if let Some((_, branch)) = &node.else_branch {
            self.visit_expr(branch);
        }
    }
    fn visit_expr_while(&mut self, node: &'ast syn::ExprWhile) {
        self.visit_expr(&node.cond);
        self.block(&node.body, Self::condition_names(&node.cond));
    }
    fn visit_arm(&mut self, node: &'ast syn::Arm) {
        self.scopes.push(bindings(&node.pat).into_keys().collect());
        if let Some((_, guard)) = &node.guard {
            self.visit_expr(guard);
        }
        self.visit_expr(&node.body);
        self.scopes.pop();
    }
    fn visit_item(&mut self, _: &'ast syn::Item) {
        // Local items cannot capture variables from their enclosing function.
    }
}

struct Body {
    source: String,
    names: BTreeMap<String, bool>,
}

fn body(source: &str, imported: &BTreeSet<String>) -> Result<Body, String> {
    let block: syn::Block =
        syn::parse_str(&format!("{{\n{source}\n}}")).map_err(|e| e.to_string())?;
    let mut places = Places {
        imported,
        scopes: Vec::new(),
        replacements: Vec::new(),
    };
    places.visit_block(&block);
    let mut exports = BTreeMap::new();
    for stmt in &block.stmts {
        let Stmt::Local(local) = stmt else { continue };
        let names = bindings(&local.pat);
        let prior = exports.keys().cloned().collect::<BTreeSet<_>>();
        exports.extend(names.iter().map(|(n, m)| (n.clone(), *m)));
        let Some(init) = &local.init else { continue };
        let Expr::Closure(closure) = init.expr.as_ref() else {
            continue;
        };
        let Pat::Ident(name) = &local.pat else {
            continue;
        };
        if closure.asyncness.is_some() {
            return Err("Native cell bindings do not yet support async closures.".into());
        }
        if closure.capture.is_some() {
            // The original program may move a local into the closure; it
            // belongs to the closure after that. Do not duplicate the value
            // in the saved tuple (or insert a hidden Clone).
            let mut captured = Places {
                imported: &prior,
                scopes: Vec::new(),
                replacements: Vec::new(),
            };
            captured.visit_expr_closure(closure);
            let closure_text = {
                let r = closure.span().byte_range();
                &source[r.start - 2..r.end - 2]
            };
            let mut consumed: BTreeSet<_> = captured
                .replacements
                .into_iter()
                .map(|(start, end, _)| source[start - 2..end - 2].to_owned())
                .collect();
            // Macro input may include identifiers and captured format
            // fields which are opaque to the expression visitor.
            if closure_text.contains('!') {
                consumed.extend(
                    closure_text
                        .split(|c: char| c != '_' && !c.is_alphanumeric())
                        .filter(|word| prior.contains(*word))
                        .map(str::to_owned),
                );
            }
            exports.retain(|word, _| !consumed.contains(word) || names.contains_key(word));
        }
        let types = closure
            .inputs
            .iter()
            .map(|p| match p {
                Pat::Type(p) => {
                    use quote::ToTokens;
                    Ok(p.ty.to_token_stream().to_string())
                }
                _ => Err("Native cell closures need explicit parameter types, e.g. |i: usize|."),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let kind = if name.mutability.is_some() {
            "FnMut"
        } else {
            "Fn"
        };
        let r = closure.span().byte_range();
        places
            .replacements
            .push((r.start, r.start, "(::std::boxed::Box::new(".into()));
        places.replacements.push((
            r.end,
            r.end,
            format!(
                ") as ::std::boxed::Box<dyn ::std::ops::{kind}({}) -> _>)",
                types.join(",")
            ),
        ));
    }

    // A final Ok(()) is the original main's return value, not a saved cell
    // result. Mask it without shifting source line numbers or evaluating it.
    if let Some(Stmt::Expr(Expr::Call(call), None)) = block.stmts.last() {
        if matches!(call.func.as_ref(), Expr::Path(f) if f.path.is_ident("Ok"))
            && call.args.len() == 1
            && matches!(call.args.first(), Some(Expr::Tuple(t)) if t.elems.is_empty())
        {
            let range = call.span().byte_range();
            places
                .replacements
                .retain(|(s, e, _)| *s < range.start || *e > range.end);
            let masked = source[range.start - 2..range.end - 2]
                .bytes()
                .map(|b| {
                    if matches!(b, b'\r' | b'\n') {
                        b as char
                    } else {
                        ' '
                    }
                })
                .collect();
            places.replacements.push((range.start, range.end, masked));
        }
    }
    let mut text = source.to_owned();
    places
        .replacements
        .sort_by_key(|(start, end, _)| (*start, *end));
    for (start, end, replacement) in places.replacements.into_iter().rev() {
        text.replace_range(start - 2..end - 2, &replacement);
    }
    Ok(Body {
        source: text,
        names: exports,
    })
}

pub(crate) fn generate(
    plan: &Plan,
    target: usize,
    declarations: bool,
) -> Result<(String, Vec<GeneratedCell>), String> {
    let mut text = plan.shared.clone();
    text.push_str(HEADER);
    text.push_str(
        r#"
#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wb_run(state: *mut ::std::ffi::c_void) -> i32 {
    if state.is_null() {
        return 1;
    }
    let state = state.cast::<__wb_env::State>();
    let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| {
        __wb_invoke(state)
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(error)) => { eprintln!("{error}"); 1 },
        Err(_) => { eprintln!("Native Rust cell panicked."); 2 },
    }
}
#[allow(unused, unreachable_code, redundant_semicolons)]
fn __wb_invoke(state: *mut __wb_env::State) -> ::std::result::Result<(), __WbError> {
"#,
    );
    if declarations {
        text.push_str("use __wb_defs::*;\n");
    }
    let mut mappings = Vec::new();
    let mut scopes = BTreeMap::<usize, BTreeMap<String, bool>>::new();
    for i in plan.order(target) {
        let cell = &plan.cells[i];
        let imported = cell.inputs.values().flatten().cloned().collect();
        let body = body(&cell.executable, &imported)
            .map_err(|error| format!("Cell {}: {error}", i + 1))?;
        let start = text.bytes().filter(|&b| b == b'\n').count() + 1;
        writeln!(
            text,
            "let __wb_cell_{i} = |__wb_state: *mut __wb_env::State| -> ::std::result::Result<_, __WbError> {{"
        )
        .unwrap();
        for (&j, used) in &cell.inputs {
            let fields = scopes
                .get(&j)
                .ok_or_else(|| format!("Cell {}: missing producer {}", i + 1, j + 1))?;
            let mut pattern = String::new();
            for (field, mutable) in fields {
                if used.contains(field) {
                    write!(
                        pattern,
                        "ref {}{field},",
                        if *mutable { "mut " } else { "" }
                    )
                    .unwrap();
                } else {
                    pattern.push_str("_,");
                }
            }
            if !used.iter().all(|name| fields.contains_key(name)) {
                return Err(format!(
                    "Cell {}: native bindings missing in producer {}",
                    i + 1,
                    j + 1
                ));
            }
            writeln!(
                text,
                "let mut __wb_loan_{j} = __WbLoan::new(__wb_state,{j})?;"
            )
            .unwrap();
            writeln!(
                text,
                "let &mut ({pattern}) = __wb_loan_{j}.get(&__wb_cell_{j})?;"
            )
            .unwrap();
        }
        let code_line = text.bytes().filter(|&b| b == b'\n').count() + 1;
        text.push_str(&body.source);
        text.push_str("\n;\nOk((");
        for name in body.names.keys() {
            write!(text, "{name},").unwrap();
        }
        text.push_str("))\n};\n");
        let end = text.bytes().filter(|&b| b == b'\n').count() + 1;
        mappings.push(GeneratedCell::new(
            i,
            start,
            code_line,
            end,
            cell.line,
            cell.code.lines().count(),
        ));
        scopes.insert(i, body.names);
    }
    writeln!(text, "let value = __wb_cell_{target}(state)?;\nunsafe {{ (&mut *state).put({target}, ::std::boxed::Box::new(value)); }}\nOk(())\n}}").unwrap();
    Ok((text, mappings))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_place_rewrite_respects_local_shadowing_and_boxes_closures() {
        let source = "let mut read = vec![];\nfile.read(&mut read)?;\nlet f = move |i: usize| read[i];\nlet file = (*file).clone();\nprintln!(\"{file}\");";
        let b = body(source, &BTreeSet::from(["file".into()])).unwrap();
        assert!(b.source.contains("(*file).read"));
        assert!(b.source.contains("::std::ops::Fn(usize) -> _"));
        assert!(b.source.ends_with("println!(\"{file}\");"));
        assert!(!b.names.contains_key("read"));
        assert!(b.names.contains_key("f"));
    }
}
