//! Notebook-local native cache. Only successful cells are published. Old
//! results may remain visible in the editor, never as usable stale bindings.
use super::{
    declarations::{self, Declaration},
    kernel::NativeProject,
    native_plan::{self, Epilogue, Export, Skip},
    Plan,
};
use crate::{
    auto::diagnostics,
    native::worker::{Environment, Worker, INTERRUPTED},
    runner,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    hash::{Hash, Hasher},
    path::Path,
    sync::{atomic::AtomicBool, Arc},
};

/// What a cell's last compile learned about values that cannot outlive it.
#[derive(Clone, Default)]
struct Learned {
    key: u64,
    skip: Skip,
    reasons: BTreeMap<String, String>,
}

#[derive(Default)]
pub(super) struct State {
    generation: u64,
    current: BTreeSet<usize>,
    retired: BTreeSet<usize>,
    runs: BTreeMap<usize, usize>,
    runtime: Option<(Worker, runner::Scratch)>,
    published: BTreeMap<usize, Declaration>,
    compiled: Option<std::path::PathBuf>,
    revision: u64,
    result_revision: BTreeMap<usize, u64>,
    /// Bindings each current cell stored in the worker.
    exports: BTreeMap<usize, Vec<Export>>,
    /// Bindings a cell defined but could not store, with the reason.
    kept_inside: BTreeMap<usize, BTreeMap<String, String>>,
    /// Slots moved out by a later cell: (producer, name) → consumer.
    consumed: BTreeMap<(usize, String), usize>,
    learned: BTreeMap<usize, Learned>,
    cancel: Arc<AtomicBool>,
}

impl State {
    pub fn is_current(&self, cell: usize) -> bool {
        self.current.contains(&cell)
    }

    pub fn current_cells(&self) -> BTreeSet<usize> {
        self.current.clone()
    }

    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// Whether `name` produced by `cell` can be used by a consumer now.
    pub fn available(&self, cell: usize, name: &str) -> Result<(), String> {
        let n = cell + 1;
        if !self.current.contains(&cell) {
            return Err(format!("Cell {n} is missing or stale. Run it first or explicitly choose Run prerequisites and cell."));
        }
        if let Some(by) = self.consumed.get(&(cell, name.to_owned())) {
            return Err(format!("`{name}` from cell {n} was moved by cell {}. Rerun cell {n} (or choose Run prerequisites and cell) to recreate it.", by + 1));
        }
        if self
            .exports
            .get(&cell)
            .into_iter()
            .flatten()
            .any(|e| e.name == name)
        {
            return Ok(());
        }
        match self.kept_inside.get(&cell).and_then(|r| r.get(name)) {
            Some(reason) => Err(format!("`{name}` from cell {n} cannot be shared with other cells: {reason}. Keep an owned value instead, for example with .clone(), .to_owned(), .collect() or a `move` closure, then rerun cell {n}.")),
            None => Err(format!("`{name}` from cell {n} is not available. Rerun cell {n}.")),
        }
    }

    pub fn description(&self) -> Value {
        json!({"mode":"native Rust","generation":self.generation,"available":true})
    }

    pub fn metrics(&self, cell: usize) -> Value {
        json!({"runs":self.runs.get(&cell).copied().unwrap_or(0)})
    }

    pub fn reset(&mut self) {
        self.runtime = None;
        self.current.clear();
        self.retired.clear();
        self.runs.clear();
        self.published.clear();
        self.compiled = None;
        self.revision = 0;
        self.result_revision.clear();
        self.exports.clear();
        self.kept_inside.clear();
        self.consumed.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn presentation_stale(&self, cell: usize) -> bool {
        self.result_revision
            .get(&cell)
            .is_some_and(|&revision| revision != self.revision)
    }

    pub fn drop_declarations_from(&mut self, index: usize) {
        // Structural changes can move cell indices. Do not keep a definition
        // associated with a different cell. Rebuild lazily on the next Run.
        if self.published.split_off(&index).is_empty() {
            return;
        }
        self.compiled = None;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn invalidate(&mut self, cell: usize) {
        if self.current.remove(&cell) {
            self.retired.insert(cell);
        }
        // Its slots are about to be forgotten; nothing of it is consumed.
        self.consumed.retain(|(producer, _), _| *producer != cell);
    }

    pub fn check_worker(&mut self) {
        if self
            .runtime
            .as_mut()
            .is_some_and(|(worker, _)| !worker.alive())
        {
            self.reset();
        }
    }

    pub fn execute(
        &mut self,
        target: usize,
        plan: &Plan,
        path: &Path,
        project: impl FnOnce() -> Result<NativeProject, String>,
    ) -> Result<(String, String), String> {
        self.check_worker();
        // Regular Run executes exactly one cell; dependencies are never run
        // implicitly. Only check that their values are present.
        for (&parent, names) in &plan.cells[target].inputs {
            for name in names {
                self.available(parent, name)?;
            }
        }
        let mut proposed = self.published.clone();
        match &plan.cells[target].declarations {
            Some(source) => {
                proposed.insert(
                    target,
                    Declaration {
                        source: source.clone(),
                        line: plan.cells[target].line,
                    },
                );
            }
            None => {
                proposed.remove(&target);
            }
        }
        let same_definitions = definitions_match(&proposed, &self.published);
        let notebook_dir = path.parent().unwrap_or(Path::new("."));
        if self.runtime.is_none() {
            let project = project()?;
            let scratch = runner::Scratch::new().map_err(|err| err.to_string())?;
            let worker = Worker::new(
                &scratch.0,
                &runner::cache_root(),
                &Environment {
                    manifest: &project.manifest,
                    deps_source: &project.deps_source,
                    lock: project.lock.as_deref(),
                    toolchain_cwd: &project.cwd,
                },
                notebook_dir,
                self.cancel.clone(),
            )?;
            self.runtime = Some((worker, scratch));
        }
        let (worker, _) = self.runtime.as_mut().expect("built native worker");
        let next_library = if proposed.is_empty() {
            None
        } else if same_definitions && self.compiled.is_some() {
            self.compiled.clone()
        } else {
            let shared = declarations::import_context(&plan.shared)?;
            let (source, mapping) = declarations::module(&shared, &proposed);
            let compiled = worker.compile_declarations(&source).map_err(|message| {
                let lines =
                    diagnostics::compiler(&message, path, &mapping, shared.lines().count(), target);
                if lines.is_empty() {
                    message
                } else {
                    lines.into_values().collect::<Vec<_>>().join("\n")
                }
            })?;
            Some(compiled)
        };
        if !self.retired.is_empty() {
            worker.forget(&self.retired.iter().copied().collect::<Vec<_>>())?;
            self.retired.clear();
        }

        // Compile; when rustc rejects keeping a value beyond the cell, stop
        // keeping it and compile again. The result is cached per cell source.
        let key = learned_key(plan, target, &self.exports);
        let mut learned = self
            .learned
            .get(&target)
            .filter(|l| l.key == key)
            .cloned()
            .unwrap_or(Learned {
                key,
                ..Learned::default()
            });
        let (generated, module) = loop {
            let generated = native_plan::generate(
                plan,
                target,
                !proposed.is_empty(),
                &self.exports,
                &learned.skip,
            )?;
            let (source, _) = super::neighbors::link(&generated.source, path)?;
            dump_generated(target, learned.skip.0.len(), &source);
            match worker.compile_cell(&source, next_library.as_deref()) {
                Ok(module) => break (generated, module),
                Err(message) if message == INTERRUPTED => return Err(message),
                Err(message) => {
                    let mut rejected = diagnostics::epilogue(&message, &generated.epilogue);
                    // An export that borrows an input also blocks putting that
                    // input back. Drop exports first; only treat an input as
                    // consumed when no export explains the error.
                    if rejected.keys().any(|s| matches!(s, Epilogue::Export(_))) {
                        rejected.retain(|s, _| matches!(s, Epilogue::Export(_)));
                    }
                    let before = learned.skip.0.len();
                    for (statement, reason) in rejected {
                        if let Epilogue::Export(name) = &statement {
                            learned.reasons.insert(name.clone(), reason);
                        }
                        learned.skip.0.insert(statement);
                    }
                    if learned.skip.0.len() == before {
                        return Err(compile_error(
                            &message, plan, path, &generated, &proposed, target,
                        ));
                    }
                }
            }
        };
        self.learned.insert(target, learned.clone());

        let result = worker.run(&module);
        self.check_worker();
        let result = result?;
        if result.status != native_plan::NOTHING_TAKEN {
            for (producer, name) in &generated.consumed {
                self.consumed.insert((*producer, name.clone()), target);
            }
        }
        let stderr = diagnostics::map_runtime(
            &result.stderr,
            path,
            &generated.mapping,
            plan.shared.lines().count(),
        );
        if result.status != 0 {
            return Err(if stderr.is_empty() {
                format!("Native execution failed with status {}.", result.status)
            } else {
                stderr
            });
        }
        if next_library != self.compiled {
            self.revision = self.revision.wrapping_add(1);
        }
        self.published = proposed;
        self.compiled = next_library;
        self.result_revision.insert(target, self.revision);
        *self.runs.entry(target).or_default() += 1;
        self.consumed.retain(|(producer, _), _| *producer != target);
        let exported: BTreeSet<_> = generated.exports.iter().map(|e| &e.name).collect();
        learned.reasons.retain(|name, _| !exported.contains(name));
        self.kept_inside.insert(target, learned.reasons);
        self.exports.insert(target, generated.exports);
        self.current.insert(target);
        Ok((result.stdout, stderr))
    }
}

/// With `WORKBENCH_DUMP_DIR` set, keep a copy of every generated cell module
/// (`cell-N-S.rs`, where S counts skipped epilogue statements) for debugging.
fn dump_generated(target: usize, skipped: usize, source: &str) {
    if let Some(dir) = std::env::var_os("WORKBENCH_DUMP_DIR") {
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            dir.join(format!("cell-{}-{skipped}.rs", target + 1)),
            source,
        );
    }
}

fn compile_error(
    message: &str,
    plan: &Plan,
    path: &Path,
    generated: &native_plan::Generated,
    proposed: &BTreeMap<usize, Declaration>,
    target: usize,
) -> String {
    let remapped = diagnostics::compiler(
        message,
        path,
        &generated.mapping,
        plan.shared.lines().count(),
        target,
    );
    let mut diagnostic = if remapped.is_empty() {
        message.to_owned()
    } else {
        remapped.into_values().collect::<Vec<_>>().join("\n")
    };
    let unresolved_name = ["[E0412]", "[E0425]", "[E0432]", "[E0433]"]
        .iter()
        .any(|code| diagnostic.contains(code));
    if unresolved_name
        && plan
            .cells
            .iter()
            .enumerate()
            .any(|(i, cell)| cell.declarations.is_some() && !proposed.contains_key(&i))
    {
        diagnostic.push_str("\nIf this name is declared in another cell, run that cell first.");
    }
    diagnostic
}

/// Identifies a cell's code and the shape of its inputs, so learned epilogue
/// rejections are reused only for an identical compile.
fn learned_key(plan: &Plan, target: usize, exports: &BTreeMap<usize, Vec<Export>>) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let cell = &plan.cells[target];
    cell.executable.hash(&mut hasher);
    for (producer, names) in &cell.inputs {
        producer.hash(&mut hasher);
        names.hash(&mut hasher);
        for export in exports.get(producer).into_iter().flatten() {
            (&export.name, export.mutable).hash(&mut hasher);
        }
    }
    hasher.finish()
}

// Keep type identity while edits change only whitespace or executable code.
fn definitions_match(a: &BTreeMap<usize, Declaration>, b: &BTreeMap<usize, Declaration>) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().all(|(i, a)| {
        b.get(i).is_some_and(|b| {
            if a.source == b.source {
                return true;
            }
            let tokens = |s: &str| {
                s.parse::<proc_macro2::TokenStream>()
                    .ok()
                    .map(|t| t.to_string())
            };
            tokens(&a.source).is_some_and(|a| tokens(&b.source).is_some_and(|b| a == b))
        })
    })
}
