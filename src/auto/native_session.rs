//! Notebook-local native cache. Only successful cells are published. Old
//! results may remain visible in the editor, never as usable stale bindings.
use super::{kernel::NativeProject, native_plan, Plan};
use crate::{auto::diagnostics, native::worker::Worker, runner};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default)]
pub(super) struct State {
    active: bool,
    generation: u64,
    current: BTreeSet<usize>,
    retired: BTreeSet<usize>,
    runs: BTreeMap<usize, usize>,
    runtime: Option<(Worker, runner::Scratch)>,
}

impl State {
    pub fn configure(&mut self, active: bool) {
        if self.active != active {
            self.reset();
            self.active = active;
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn is_current(&self, cell: usize) -> bool {
        self.current.contains(&cell)
    }

    pub fn current_cells(&self) -> BTreeSet<usize> {
        self.current.clone()
    }

    pub fn description(&self) -> Value {
        if !self.active {
            return Value::Null;
        }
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
        self.generation = self.generation.wrapping_add(1);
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
        let (source, mapping) = native_plan::generate(plan, target)?;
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
        if !self.retired.is_empty() {
            worker.forget(&self.retired.iter().copied().collect::<Vec<_>>())?;
            self.retired.clear();
        }
        let result = worker.run(&source).map_err(|message| {
            let remapped = diagnostics::compiler(
                &message,
                path,
                &mapping,
                plan.shared.lines().count(),
                target,
            );
            if remapped.is_empty() {
                message
            } else {
                remapped.into_values().collect::<Vec<_>>().join("\n")
            }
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
        *self.runs.entry(target).or_default() += 1;
        self.current.insert(target);
        Ok((result.stdout, stderr))
    }
}
