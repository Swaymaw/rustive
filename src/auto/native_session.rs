//! Notebook-local native cache. Only successful cells are published. Old
//! results may remain visible in the editor, never as usable stale bindings.
use super::{
    declarations::{self, Declaration},
    kernel::NativeProject,
    native_plan, Plan,
};
use crate::{auto::diagnostics, native::worker::Worker, runner};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct State {
    generation: u64,
    current: BTreeSet<usize>,
    retired: BTreeSet<usize>,
    runs: BTreeMap<usize, usize>,
    runtime: Option<(Worker, runner::Scratch)>,
    published: BTreeMap<usize, Declaration>,
    compiled: Option<PathBuf>,
    revision: u64,
    result_revision: BTreeMap<usize, u64>,
}

impl State {
    pub fn is_current(&self, cell: usize) -> bool {
        self.current.contains(&cell)
    }

    pub fn current_cells(&self) -> BTreeSet<usize> {
        self.current.clone()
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
        // The planner orders these by dependency, but regular Run calls
        // exactly one cell. No dependency code is ever invoked here.
        for &parent in plan.cells[target].inputs.keys() {
            if !self.current.contains(&parent) {
                return Err(format!("Cell {} is missing or stale. Run it first or explicitly choose Run prerequisites and cell.", parent+1));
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
        let (source, mapping) = native_plan::generate(plan, target, !proposed.is_empty())?;
        let (source, _) = super::neighbors::link(&source, path)?;
        if self.runtime.is_none() {
            let project = project()?;
            let scratch = runner::Scratch::new().map_err(|err| err.to_string())?;
            if let Some(lock) = &project.lock {
                fs::copy(lock, scratch.0.join("Cargo.lock"))
                    .map_err(|e| format!("Reading Cargo kernel lockfile: {e}"))?;
            }
            let worker = Worker::new(
                &scratch.0,
                &project.manifest,
                &project.deps_source,
                &project.cwd,
                path.parent().unwrap_or(Path::new(".")),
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
        let result =
            worker
                .run(&source, next_library.as_deref())
                .map_err(|message| {
                    let remapped = diagnostics::compiler(
                        &message,
                        path,
                        &mapping,
                        plan.shared.lines().count(),
                        target,
                    );
                    let mut diagnostic = if remapped.is_empty() {
                        message
                    } else {
                        remapped.into_values().collect::<Vec<_>>().join("\n")
                    };
                    let unresolved_name = ["[E0412]", "[E0425]", "[E0432]", "[E0433]"]
                        .iter()
                        .any(|code| diagnostic.contains(code));
                    if unresolved_name
                        && plan.cells.iter().enumerate().any(|(i, cell)| {
                            cell.declarations.is_some() && !proposed.contains_key(&i)
                        })
                    {
                        diagnostic.push_str(
                            "\nIf this name is declared in another cell, run that cell first.",
                        );
                    }
                    diagnostic
                });
        self.check_worker();
        let result = result?;
        let stderr =
            diagnostics::map_runtime(&result.stderr, path, &mapping, plan.shared.lines().count());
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
        self.current.insert(target);
        Ok((result.stdout, stderr))
    }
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
