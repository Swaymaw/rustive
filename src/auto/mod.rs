mod declarations;
mod diagnostics;
mod kernel;
mod native_plan;
mod native_session;
mod neighbors;
mod plan;

use crate::native;
use plan::Plan;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
};

const MAX_SOURCE_BYTES: usize = 1024 * 1024;
const MAX_CELLS: usize = 128;
const LOG_LIMIT: usize = 24 * 1024;

#[derive(Clone, Serialize)]
struct Output {
    stdout: String,
    stderr: String,
    error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Ran,
    Reused,
    Failed,
}

#[derive(Serialize)]
struct Step {
    cell: usize,
    status: Status,
}

impl Step {
    fn new(zero_based: usize, status: Status) -> Self {
        Self {
            cell: zero_based + 1,
            status,
        }
    }
}

fn clip(s: &str) -> String {
    let mut end = s.len().min(LOG_LIMIT);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    if end == s.len() {
        s.to_owned()
    } else {
        format!("{}\n[Workbench: output preview truncated]", &s[..end])
    }
}

pub(crate) struct Session {
    path: PathBuf,
    kernel: Option<kernel::Kernel>,
    plan: Option<Plan>,
    linked: Option<u64>,
    history: BTreeMap<usize, (String, Output)>,
    outputs: BTreeMap<usize, Output>,
    resident: native_session::State,
}

impl Session {
    /// A notebook session. `recipe` is a projected Cargo kernel (see
    /// `lab::registry`); without one the session uses Standalone Rust.
    pub(crate) fn new(path: &Path, recipe: Option<&Value>) -> Result<Self, String> {
        Ok(Self {
            path: path.to_owned(),
            kernel: recipe.map(kernel::Kernel::from_recipe).transpose()?,
            plan: None,
            linked: None,
            history: BTreeMap::new(),
            outputs: BTreeMap::new(),
            resident: native_session::State::default(),
        })
    }

    /// Set to stop the current compile or run of this session from another
    /// thread. Stopping a running cell ends the worker and its values.
    pub(crate) fn cancel_handle(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.resident.cancel_handle()
    }

    fn invalidate(&mut self, mut dirty: BTreeSet<usize>) {
        if let Some(plan) = &self.plan {
            // Edges only go to earlier cells, so one forward pass suffices.
            for (i, cell) in plan.cells.iter().enumerate() {
                if cell.inputs.keys().any(|parent| dirty.contains(parent)) {
                    dirty.insert(i);
                }
            }
        }
        for i in dirty {
            self.resident.invalidate(i);
            self.outputs.remove(&i);
        }
    }

    fn refresh(&mut self, expected: Option<&str>) -> Result<(), String> {
        let source = fs::read_to_string(&self.path).map_err(|e| e.to_string())?;
        if expected.is_some_and(|checked| checked != source) {
            return Err("Source changed on disk before the run. Reload source.".into());
        }
        if source.len() > MAX_SOURCE_BYTES {
            return Err("Notebook exceeds 1 MiB".into());
        }
        self.resident.check_worker();
        let same = self.plan.as_ref().is_some_and(|p| p.original == source);
        if same && self.linked.is_none() {
            return Ok(());
        }
        let next = if same {
            None
        } else {
            Some(Plan::parse(source)?)
        };
        let plan = next
            .as_ref()
            .or(self.plan.as_ref())
            .expect("parsed or retained plan");
        if plan.cells.len() > MAX_CELLS {
            return Err(format!("At most {MAX_CELLS} cells are supported."));
        }
        let (_, paths) = neighbors::link(&plan.shared, &self.path)?;
        let linked = (!paths.is_empty())
            .then(|| neighbors::stamp(&paths))
            .transpose()?;
        let dependencies_changed = self.linked != linked;
        self.linked = linked;
        match next {
            Some(next) => self.replace_plan(next, dependencies_changed),
            None if dependencies_changed => {
                self.resident.drop_declarations_from(0);
                self.invalidate(self.resident.current_cells());
            }
            None => {}
        }
        Ok(())
    }

    fn replace_plan(&mut self, next: Plan, dependencies_changed: bool) {
        if let Some(previous) = &self.plan {
            let clear_all = dependencies_changed || previous.shared_key != next.shared_key;
            // Structural edits invalidate positions after the first shifted cell.
            let shift = (previous.cells.len() != next.cells.len()).then(|| {
                previous
                    .cells
                    .iter()
                    .zip(&next.cells)
                    .position(|(a, b)| a.code != b.code || a.label != b.label)
                    .unwrap_or(previous.cells.len().min(next.cells.len()))
            });
            if clear_all {
                self.resident.drop_declarations_from(0);
            } else if let Some(i) = shift {
                self.resident.drop_declarations_from(i);
            } else {
                let earliest_move = previous.cells.iter().zip(&next.cells).enumerate().find_map(
                    |(i, (old, new))| {
                        let same =
                            |a: &plan::Cell, b: &plan::Cell| a.code == b.code && a.label == b.label;
                        (!same(old, new) && previous.cells.iter().any(|other| same(other, new)))
                            .then_some(i)
                    },
                );
                if let Some(i) = earliest_move {
                    self.resident.drop_declarations_from(i);
                }
            }
            if let Some(i) = shift {
                self.history.retain(|&cell, _| cell < i);
            } else {
                // Don't attach moved output to another cell with the same label.
                let prior_codes = previous
                    .cells
                    .iter()
                    .map(|c| c.code.as_str())
                    .collect::<BTreeSet<_>>();
                self.history.retain(|&i, _| {
                    previous
                        .cells
                        .get(i)
                        .zip(next.cells.get(i))
                        .is_some_and(|(old, new)| {
                            old.code == new.code || !prior_codes.contains(new.code.as_str())
                        })
                });
            }
            let dirty = previous
                .cells
                .iter()
                .enumerate()
                .filter(|(i, old)| {
                    clear_all
                        || shift.is_some_and(|j| *i >= j)
                        || next
                            .cells
                            .get(*i)
                            .is_none_or(|new| old.code != new.code || old.inputs != new.inputs)
                })
                .map(|(i, _)| i)
                .collect();
            self.invalidate(dirty);
        }
        self.plan = Some(next);
    }

    fn index(&self, query: &Value) -> Result<usize, String> {
        let plan = self.plan.as_ref().ok_or("Missing notebook")?;
        let target = query["cell"]
            .as_u64()
            .and_then(|id| id.checked_sub(1))
            .and_then(|id| usize::try_from(id).ok())
            .ok_or("Cell does not exist")?;
        let cell = plan.cells.get(target).ok_or("Cell does not exist")?;
        if cell.markdown.is_some() {
            return Err("Markdown cells are rendered, not executed.".into());
        }
        Ok(target)
    }

    fn run_cell(&mut self, target: usize) -> Step {
        self.invalidate(BTreeSet::from([target]));
        let plan = self.plan.as_ref().expect("run requires a parsed notebook");
        let cell = &plan.cells[target];
        let path = &self.path;
        let prepare = || match &self.kernel {
            Some(kernel) => kernel.native_project(),
            None => Ok(kernel::NativeProject::standalone(
                path.parent().unwrap_or(Path::new(".")),
            )),
        };
        let result =
            native::validate_marker(&plan.original).and_then(|()| match &cell.parse_error {
                Some(error) => Err(error.clone()),
                None => self.resident.execute(target, plan, path, prepare),
            });
        match result {
            Ok((stdout, stderr)) => {
                let output = Output {
                    stdout: clip(&stdout),
                    stderr: clip(&stderr),
                    error: None,
                };
                self.history
                    .insert(target, (cell.label.clone(), output.clone()));
                self.outputs.insert(target, output);
                Step::new(target, Status::Ran)
            }
            Err(error) => {
                self.outputs.insert(
                    target,
                    Output {
                        stdout: String::new(),
                        stderr: clip(&format!("{error}\n")),
                        error: Some(format!(
                            "Cell {}: Native Rust cell did not complete.",
                            target + 1
                        )),
                    },
                );
                Step::new(target, Status::Failed)
            }
        }
    }

    fn run_batch(&mut self, order: Vec<usize>, reuse_before: Option<usize>) -> Vec<Step> {
        // A producer is reused only if every value the batch needs from it is
        // still there (a later cell may have moved one out).
        let mut needed = BTreeMap::<usize, BTreeSet<String>>::new();
        if let Some(plan) = &self.plan {
            for &i in &order {
                for (&producer, names) in &plan.cells[i].inputs {
                    needed
                        .entry(producer)
                        .or_default()
                        .extend(names.iter().cloned());
                }
            }
        }
        let mut activity = Vec::with_capacity(order.len());
        for i in order {
            let reusable = self.resident.is_current(i)
                && needed
                    .get(&i)
                    .into_iter()
                    .flatten()
                    .all(|name| self.resident.available(i, name).is_ok());
            if reuse_before.is_some_and(|target| i != target) && reusable {
                activity.push(Step::new(i, Status::Reused));
                continue;
            }
            let step = self.run_cell(i);
            let failed = step.status == Status::Failed;
            activity.push(step);
            if failed {
                break;
            }
        }
        activity
    }

    fn state(&self) -> Value {
        let cells: Vec<_> = self.plan.iter().flat_map(|p| p.cells.iter()).enumerate().map(|(i, c)| {
            let current = self.resident.is_current(i);
            let last = self.history.get(&i).filter(|(label,_)| label == &c.label)
                .map(|(_, output)| json!({"output":output}));
            json!({"number":i+1,"label":c.label,"line":c.line,"code":c.code,
                "deps":c.inputs.keys().map(|i|i+1).collect::<Vec<_>>(),"exports":c.exports,
                "inputs":c.inputs.iter().map(|(i, names)|(i+1,names)).collect::<BTreeMap<_,_>>(),
                "parse_error":c.parse_error, "cached":current,"resident_stats":self.resident.metrics(i),
                "output":self.outputs.get(&i),"last":last,"stale":last.is_some() && (!current || self.resident.presentation_stale(i)),
                "edit_from":c.edit_from,"edit_to":c.edit_to,
                "kind":if c.markdown.is_some(){"markdown"}else{"rust"},"markdown":c.markdown})
        }).collect();
        json!({"cells":cells,"diagnostics":"","resident":self.resident.description()})
    }

    pub(crate) fn dispatch(&mut self, query: Value) -> Value {
        let result = self.action(&query);
        let mut state = self.state();
        match result {
            Ok(activity) => {
                state["ok"] = json!(true);
                state["activity"] = json!(activity);
            }
            Err(error) => {
                state["ok"] = json!(false);
                state["error"] = json!(error);
            }
        }
        state
    }

    fn action(&mut self, query: &Value) -> Result<Option<Vec<Step>>, String> {
        self.refresh(query["expected_source"].as_str())?;
        match query["action"].as_str() {
            Some("state") => Ok(None),
            Some("run") => Ok(Some(vec![self.run_cell(self.index(query)?)])),
            Some("run_with_prerequisites") => {
                let target = self.index(query)?;
                let order = self.plan.as_ref().expect("refreshed plan").order(target);
                Ok(Some(self.run_batch(order, Some(target))))
            }
            Some("run_all") => {
                let order: Vec<_> = self
                    .plan
                    .as_ref()
                    .expect("refreshed plan")
                    .cells
                    .iter()
                    .enumerate()
                    .filter_map(|(i, c)| c.markdown.is_none().then_some(i))
                    .collect();
                self.invalidate(order.iter().copied().collect());
                Ok(Some(self.run_batch(order, None)))
            }
            Some("invalidate") => {
                self.invalidate(BTreeSet::from([self.index(query)?]));
                Ok(None)
            }
            Some("reset") => {
                self.history.clear();
                self.outputs.clear();
                self.resident.reset();
                Ok(None)
            }
            _ => Err("Unknown action".into()),
        }
    }
}

/// Line-delimited JSON protocol used by the integration tests.
pub fn engine(path: &Path, recipe: Option<&Path>) -> Result<(), String> {
    let recipe = recipe
        .map(|file| -> Result<Value, String> {
            let text = fs::read_to_string(file).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| e.to_string())
        })
        .transpose()?;
    let mut session = Session::new(path, recipe.as_ref())?;
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(command) => session.dispatch(command),
            Err(e) => json!({"ok":false,"error":e.to_string()}),
        };
        writeln!(output, "{response}")
            .and_then(|_| output.flush())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
