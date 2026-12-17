//! Native cell code generation.
//!
//! Every exported binding lives in its own worker slot `(cell, name)`. A cell
//! takes its inputs out of their slots into ordinary locals of their real
//! type, so the cell body is unmodified Rust (macros, method calls and moves
//! behave as in `main`). The body runs in an inner closure that stores the
//! cell's own bindings when it succeeds; afterwards every input the body did
//! not move is put back, even when the body returned an error or panicked.
//!
//! Earlier cells appear as never-called "witness" closures. They let rustc
//! infer each input's type from the producer's own source, so values are
//! retrieved with a checked downcast rather than a cast.
//!
//! The put-back and export statements each occupy their own generated line.
//! When rustc rejects one (the value was moved, or borrows data that ends
//! with the cell), the session drops that statement and recompiles: the
//! compiler decides what can outlive a cell.
use super::plan::{GeneratedCell, Plan};
use crate::syntax::{cell_range, lines, parse_block};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use syn::{spanned::Spanned, visit::Visit, Expr, Pat, Stmt};

const HEADER: &str = r#"
#[allow(unused_imports)]
use __wb_env::__deps::*;
type __WbError = ::std::boxed::Box<dyn ::std::error::Error>;
type __WbState = *mut __wb_env::State;
static __WB_STARTED: ::std::sync::atomic::AtomicBool = ::std::sync::atomic::AtomicBool::new(false);

// `F` is the never-called witness closure of the producing cell and `P`
// projects one of its exports, so `T` is the producer's real binding type.
#[allow(dead_code)]
fn __wb_check<R, T: 'static, F, P>(state: __WbState, cell: usize, name: &str, _: &F, _: P) -> ::std::result::Result<(), __WbError>
where
    F: Fn(__WbState) -> ::std::result::Result<R, __WbError>,
    P: FnOnce(R) -> T,
{
    unsafe { &*state }.check::<T>(cell, name).map_err(::std::convert::Into::into)
}
#[allow(dead_code)]
fn __wb_take<R, T: 'static, F, P>(state: __WbState, cell: usize, name: &str, _: &F, _: P) -> T
where
    F: Fn(__WbState) -> ::std::result::Result<R, __WbError>,
    P: FnOnce(R) -> T,
{
    unsafe { &mut *state }.take::<T>(cell, name).expect("checked native binding")
}
#[allow(dead_code)]
fn __wb_put<T: 'static>(state: __WbState, cell: usize, name: &str, value: T) {
    unsafe { &mut *state }.put(cell, name, value)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wb_run(state: *mut ::std::ffi::c_void) -> i32 {
    if state.is_null() {
        return 1;
    }
    let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| __wb_invoke(state.cast())));
    let started = __WB_STARTED.load(::std::sync::atomic::Ordering::SeqCst);
    match result {
        Ok(Ok(())) => 0,
        // 4: inputs were checked and nothing was taken from the session.
        Ok(Err(error)) => { eprintln!("{error}"); if started { 1 } else { 4 } },
        Err(_) => { eprintln!("Native Rust cell panicked."); 2 },
    }
}
"#;

/// Exit status of a cell that failed before taking any input.
pub(crate) const NOTHING_TAKEN: i32 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Export {
    pub name: String,
    pub mutable: bool,
}

/// A generated statement that keeps a value beyond the cell.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Epilogue {
    /// Store the cell's own binding.
    Export(String),
    /// Put an input back into its producer's slot.
    Return(usize, String),
}

/// Epilogue statements rustc rejected for this cell's current code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Skip(pub BTreeSet<Epilogue>);

pub(crate) struct Generated {
    pub source: String,
    pub mapping: Vec<GeneratedCell>,
    /// Generated line → the epilogue statement on that line.
    pub epilogue: BTreeMap<usize, Epilogue>,
    /// Bindings the target cell stores.
    pub exports: Vec<Export>,
    /// Inputs the target cell moves and does not put back.
    pub consumed: Vec<(usize, String)>,
}

/// Generated text with a running 1-based line counter.
struct Text {
    text: String,
    line: usize,
}

impl Text {
    fn push(&mut self, s: &str) {
        self.line += lines(s);
        self.text.push_str(s);
    }
    fn line(&mut self, s: &str) -> usize {
        let at = self.line;
        self.push(s);
        self.push("\n");
        at
    }
}

struct Body {
    source: String,
    exports: Vec<Export>,
}

/// Top-level bindings of a cell, and its source prepared for a closure body:
/// closures bound with `let` are boxed as `dyn Fn` so their type is shared
/// across separately compiled modules, and a trailing `Ok(())` (main's own
/// return value) is masked.
fn body(source: &str) -> Result<Body, String> {
    let block = parse_block(source).map_err(|e| e.to_string())?;
    let mut exports = BTreeMap::<String, bool>::new();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for stmt in &block.stmts {
        let Stmt::Local(local) = stmt else { continue };
        exports.extend(bindings(&local.pat));
        let Some(init) = &local.init else { continue };
        let (Expr::Closure(closure), Pat::Ident(name)) = (init.expr.as_ref(), &local.pat) else {
            continue;
        };
        if closure.asyncness.is_some() {
            return Err("Native cell bindings do not yet support async closures.".into());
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
        let r = cell_range(closure.span());
        edits.push((r.start, r.start, "(::std::boxed::Box::new(".into()));
        edits.push((
            r.end,
            r.end,
            format!(
                ") as ::std::boxed::Box<dyn ::std::ops::{kind}({}) -> _>)",
                types.join(",")
            ),
        ));
    }
    if let Some(Stmt::Expr(Expr::Call(call), None)) = block.stmts.last() {
        let is_unit_ok = matches!(call.func.as_ref(), Expr::Path(f) if f.path.is_ident("Ok"))
            && call.args.len() == 1
            && matches!(call.args.first(), Some(Expr::Tuple(t)) if t.elems.is_empty());
        if is_unit_ok {
            let r = cell_range(call.span());
            edits.push((r.start, r.end, crate::syntax::blanked(&source[r.clone()])));
        }
    }
    let mut text = source.to_owned();
    edits.sort_by_key(|(start, end, _)| (*start, *end));
    for (start, end, replacement) in edits.into_iter().rev() {
        text.replace_range(start..end, &replacement);
    }
    Ok(Body {
        source: text,
        exports: exports
            .into_iter()
            .map(|(name, mutable)| Export { name, mutable })
            .collect(),
    })
}

fn bindings(pat: &Pat) -> BTreeMap<String, bool> {
    #[derive(Default)]
    struct Names(BTreeMap<String, bool>);
    impl<'ast> Visit<'ast> for Names {
        fn visit_pat_ident(&mut self, node: &'ast syn::PatIdent) {
            self.0
                .insert(node.ident.to_string(), node.mutability.is_some());
            syn::visit::visit_pat_ident(self, node);
        }
    }
    let mut names = Names::default();
    names.visit_pat(pat);
    names.0
}

/// `let [mut] name = __wb_take(…)` for each input of `cell`, typed by the
/// producer's witness. Returns (statement, producer, name) triples.
fn imports(
    plan: &Plan,
    cell: usize,
    exported: &BTreeMap<usize, Vec<Export>>,
) -> Result<Vec<(String, usize, String)>, String> {
    let mut out = Vec::new();
    for (&producer, used) in &plan.cells[cell].inputs {
        let fields = exported.get(&producer).ok_or_else(|| {
            format!(
                "Cell {} is missing or stale. Run it first or explicitly choose Run prerequisites and cell.",
                producer + 1
            )
        })?;
        for name in used {
            let Some(index) = fields.iter().position(|f| &f.name == name) else {
                return Err(format!(
                    "`{name}` from cell {} is not available. Rerun cell {}.",
                    producer + 1,
                    producer + 1
                ));
            };
            let pattern = (0..fields.len())
                .map(|i| if i == index { "__wb_v," } else { "_," })
                .collect::<String>();
            let call = format!(
                "(__wb_state, {producer}, {name:?}, &__wb_cell_{producer}, |({pattern})| __wb_v)"
            );
            let mutable = if fields[index].mutable { "mut " } else { "" };
            out.push((
                format!("{mutable}{name} = __wb_take{call}"),
                producer,
                name.clone(),
            ));
        }
    }
    Ok(out)
}

/// Generate the module that runs `target`. `exported` holds the bindings each
/// earlier cell actually stored; `skip` lists epilogue statements to omit.
pub(crate) fn generate(
    plan: &Plan,
    target: usize,
    declarations: bool,
    exported: &BTreeMap<usize, Vec<Export>>,
    skip: &Skip,
) -> Result<Generated, String> {
    let mut text = Text {
        text: String::new(),
        line: 1,
    };
    text.push(&plan.shared);
    text.push(HEADER);
    text.line("#[allow(unused, unreachable_code, redundant_semicolons)]");
    text.line("fn __wb_invoke(__wb_root: __WbState) -> ::std::result::Result<(), __WbError> {");
    if declarations {
        text.line("use __wb_defs::*;");
    }
    let mut mapping = Vec::new();
    let mut epilogue = BTreeMap::new();
    let mut exports = Vec::new();
    let mut consumed = Vec::new();
    for i in plan.order(target) {
        let cell = &plan.cells[i];
        let body = body(&cell.executable).map_err(|error| format!("Cell {}: {error}", i + 1))?;
        let inputs = imports(plan, i, exported).map_err(|e| format!("Cell {}: {e}", i + 1))?;
        let start = text.line;
        let code_line;
        if i != target {
            // Witness: type-checked only, never called.
            let stored = exported
                .get(&i)
                .ok_or_else(|| format!("Cell {}: missing producer {}", target + 1, i + 1))?;
            text.line(&format!(
                "let __wb_cell_{i} = |__wb_state: __WbState| -> ::std::result::Result<_, __WbError> {{"
            ));
            for (statement, _, _) in &inputs {
                text.line(&format!("let {statement};"));
            }
            code_line = text.line;
            text.push(&body.source);
            text.push("\n;\nOk((");
            for export in stored {
                text.push(&format!("{},", export.name));
            }
            text.line("))\n};");
        } else {
            text.line(&format!(
                "let __wb_cell_{i} = |__wb_state: __WbState| -> ::std::result::Result<(), __WbError> {{"
            ));
            for (statement, _, _) in &inputs {
                let check = statement
                    .split_once("__wb_take")
                    .map(|(_, call)| call)
                    .expect("generated take");
                text.line(&format!("__wb_check{check}?;"));
            }
            for (statement, _, _) in &inputs {
                text.line(&format!("let {statement};"));
            }
            text.line("__WB_STARTED.store(true, ::std::sync::atomic::Ordering::SeqCst);");
            text.line("let __wb_result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| -> ::std::result::Result<(), __WbError> {");
            code_line = text.line;
            text.push(&body.source);
            text.push("\n;\n");
            // Store each binding on its own line, so a rejection names it.
            exports = body
                .exports
                .iter()
                .filter(|e| !skip.0.contains(&Epilogue::Export(e.name.clone())))
                .cloned()
                .collect();
            for export in &exports {
                let line = text.line(&format!(
                    "__wb_put(__wb_state, {i}, {:?}, {});",
                    export.name, export.name
                ));
                epilogue.insert(line, Epilogue::Export(export.name.clone()));
            }
            text.line("Ok(())\n}));");
            for (_, producer, name) in &inputs {
                let put = Epilogue::Return(*producer, name.clone());
                if skip.0.contains(&put) {
                    consumed.push((*producer, name.clone()));
                    continue;
                }
                let line = text.line(&format!(
                    "__wb_put(__wb_state, {producer}, {name:?}, {name});"
                ));
                epilogue.insert(line, put);
            }
            text.line("match __wb_result { Ok(result) => result, Err(panic) => ::std::panic::resume_unwind(panic) }\n};");
        }
        mapping.push(GeneratedCell::new(
            i,
            start,
            code_line,
            text.line,
            cell.line,
            cell.code.lines().count(),
        ));
    }
    let mut source = text.text;
    writeln!(source, "__wb_cell_{target}(__wb_root)\n}}").unwrap();
    Ok(Generated {
        source,
        mapping,
        epilogue,
        exports,
        consumed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_stay_unmodified_except_boxed_closures_and_main_result() {
        let source = "let mut read = vec![];\nfile.read(&mut read)?;\nlet f = move |i: usize| read[i];\nlet file = file.clone();\nassert_eq!(file, 1);\nOk(())";
        let b = body(source).unwrap();
        assert!(b.source.contains("file.read(&mut read)?"));
        assert!(b.source.contains("assert_eq!(file, 1);"));
        assert!(b.source.contains("::std::ops::Fn(usize) -> _"));
        assert!(!b.source.contains("Ok(())"));
        assert_eq!(b.source.lines().count(), source.lines().count());
        let names: Vec<_> = b
            .exports
            .iter()
            .map(|e| (e.name.as_str(), e.mutable))
            .collect();
        assert_eq!(names, [("f", false), ("file", false), ("read", true)]);
    }

    #[test]
    fn untyped_closure_bindings_are_rejected() {
        assert!(body("let f = |i| i + 1;").is_err());
    }

    #[test]
    fn epilogue_statements_are_on_their_own_lines() {
        let plan = Plan::parse(
            "fn main() {\n// %% a\nlet s = String::new();\n// %% b\nlet t = s;\nlet n = 1u8;\n}\n"
                .into(),
        )
        .unwrap();
        let exported = BTreeMap::from([(
            0,
            vec![Export {
                name: "s".into(),
                mutable: false,
            }],
        )]);
        let skip = Skip(BTreeSet::from([Epilogue::Export("t".into())]));
        let generated = generate(&plan, 1, false, &exported, &skip).unwrap();
        let lines: Vec<_> = generated.source.lines().collect();
        for (&line, statement) in &generated.epilogue {
            let text = lines[line - 1];
            match statement {
                Epilogue::Export(name) => assert!(text.contains(name.as_str())),
                Epilogue::Return(cell, name) => {
                    assert_eq!(*cell, 0);
                    assert!(text.starts_with("__wb_put") && text.contains(name.as_str()));
                }
            }
        }
        assert_eq!(
            generated.exports,
            [Export {
                name: "n".into(),
                mutable: false
            }]
        );
        assert!(generated.consumed.is_empty());
    }
}
