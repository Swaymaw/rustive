mod diagnostics;
mod kernel;
mod native_plan;
mod native_session;
mod neighbors;
mod plan;
use crate::{failure, native, runner};
use plan::{GeneratedCell, Plan};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const MANIFEST: &str = r#"
[package]
name = "rnb-auto-worker"
version = "0.0.0"
edition = "2021"

[dependencies]
serde = "=1.0.230"
serde_json = { version = "=1.0.157", features = ["float_roundtrip"] }
"#;

fn clip(s: &str) -> String {
    const LOG_LIMIT: usize = 24576;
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

type Schemas = BTreeMap<usize, BTreeSet<String>>;
type CompileErrors = BTreeMap<usize, String>;

pub(crate) struct Session {
    path: PathBuf,
    kernel: Option<kernel::Kernel>,
    history: BTreeMap<usize, (String, Value)>,
    base: runner::Scratch,
    plan: Option<Plan>,
    built: Option<Schemas>,
    linked: Option<u64>,
    cache: Schemas,
    logs: BTreeMap<usize, Value>,
    diagnostics: String,
    mapping: Vec<GeneratedCell>,
    resident: native_session::State,
    force_native: bool,
}

impl Session {
    pub(crate) fn new(path: &Path, recipe: Option<&Path>) -> Result<Self, String> {
        let base = runner::Scratch::new().map_err(|e| e.to_string())?;
        fs::create_dir(base.0.join("src"))
            .and_then(|_| fs::create_dir(base.0.join("cache")))
            .and_then(|_| fs::write(base.0.join("Cargo.toml"), MANIFEST))
            .map_err(|e| e.to_string())?;
        let kernel = recipe
            .map(|cfg| kernel::Kernel::load(cfg, &base.0))
            .transpose()?;
        if let Some(kernel) = &kernel {
            kernel.initialize(&base.0)?;
        }
        Ok(Self {
            kernel,
            history: BTreeMap::new(),
            path: path.to_owned(),
            base,
            plan: None,
            built: None,
            linked: None,
            cache: Schemas::new(),
            logs: BTreeMap::new(),
            diagnostics: String::new(),
            mapping: Vec::new(),
            resident: native_session::State::default(),
            force_native: false,
        })
    }

    pub(crate) fn prefer_native(&mut self, enabled: bool) {
        self.force_native = enabled;
    }

    fn cache_file(&self, i: usize) -> PathBuf {
        self.base.0.join("cache").join(format!("{i}.json"))
    }

    fn invalidate(&mut self, mut dirty: BTreeSet<usize>) {
        if let Some(plan) = &self.plan {
            for (i, cell) in plan.cells.iter().enumerate() {
                if cell.inputs.keys().any(|idx| dirty.contains(idx)) {
                    dirty.insert(i);
                }
            }
        }
        for i in dirty {
            self.cache.remove(&i);
            self.resident.invalidate(i);
            self.logs.remove(&i);
            let _ = fs::remove_file(self.cache_file(i));
        }
    }

    fn refresh(&mut self, expected: Option<&str>) -> Result<(), String> {
        let src = fs::read_to_string(&self.path).map_err(|e| e.to_string())?;
        if expected.is_some_and(|checked| checked != src) {
            return Err("Source changed on disk before the run. Reload source.".into());
        }
        if src.len() > 1024 * 1024 {
            return Err("Notebook exceeds 1 MiB".into());
        }
        self.resident
            .configure(self.force_native || native::marker(&src));
        self.resident.check_worker();
        let is_resident = self.resident.is_active();
        let same = self.plan.as_ref().is_some_and(|p| p.original == src);
        if same && self.linked.is_none() {
            return Ok(());
        }
        let plan = if same { None } else { Some(Plan::parse(src)?) };
        let shared = &plan.as_ref().or(self.plan.as_ref()).unwrap().shared;
        let (_, paths) = neighbors::link(shared, &self.path)?;
        let linked = (!paths.is_empty())
            .then(|| neighbors::stamp(&paths))
            .transpose()?;
        if same {
            if self.linked != linked {
                let mut dirty = self.resident.current_cells();
                dirty.extend(self.cache.keys().copied());
                self.invalidate(dirty);
                self.built = None;
                self.diagnostics.clear();
            }
            self.linked = linked;
            return Ok(());
        }
        let plan = plan.unwrap();
        if plan.cells.len() > 128 {
            return Err("At most 128 cells are supported".into());
        }
        let dependencies_changed = self.linked != linked;
        self.linked = linked;
        if let Some(previous) = &self.plan {
            let clear = dependencies_changed || previous.shared_key != plan.shared_key;
            // An append preserves every preceding cell's cache. Insert/delete
            // only change positional cache identity at the first shifted slot.
            let shift = (previous.cells.len() != plan.cells.len()).then(|| {
                previous
                    .cells
                    .iter()
                    .zip(&plan.cells)
                    .position(|(a, b)| a.code != b.code || a.label != b.label)
                    .unwrap_or(previous.cells.len().min(plan.cells.len()))
            });
            if let Some(i) = shift {
                self.history.retain(|&cell, _| cell < i);
            }
            if shift.is_none() {
                // Reordering duplicate labels must not attach another cell's
                // stale result to the same numeric position.
                let prior_codes = previous
                    .cells
                    .iter()
                    .map(|c| c.code.as_str())
                    .collect::<BTreeSet<_>>();
                self.history.retain(|&i, _| {
                    previous
                        .cells
                        .get(i)
                        .zip(plan.cells.get(i))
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
                    clear
                        || shift.is_some_and(|j| *i >= j)
                        || plan.cells.get(*i).is_none_or(|new| {
                            old.code != new.code
                                || (!is_resident && old.exports != new.exports)
                                || old.inputs != new.inputs
                        })
                })
                .map(|(i, _)| i)
                .collect();
            self.invalidate(dirty);
        }
        self.built = None;
        self.diagnostics.clear();
        self.plan = Some(plan);
        Ok(())
    }

    fn build(&mut self, schema: &Schemas, target: usize) -> Result<(), CompileErrors> {
        if self.built.as_ref() == Some(schema) {
            return Ok(());
        }
        self.built = None;
        let plan = self.plan.as_ref().unwrap();
        let root = &self.base.0;
        let fail = |error: String| BTreeMap::from([(target, error)]);
        let (generated, mapping) = plan.generate(self.kernel.is_some(), schema);
        let (generated, _) = neighbors::link(&generated, &self.path).map_err(fail)?;
        fs::write(root.join("src/main.rs"), generated).map_err(|e| fail(e.to_string()))?;
        let built = if let Some(kernel) = &self.kernel {
            kernel.compile(root)
        } else {
            let mut cargo =
                Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
            let mut remap = OsString::from("src/main.rs=");
            remap.push("generated-cell-wrapper.rs");
            cargo
                .current_dir(root)
                .env("CARGO_TARGET_DIR", root.join("target"))
                .args([
                    "rustc",
                    "--offline",
                    "--quiet",
                    "--color",
                    "never",
                    "--message-format=json",
                    "--",
                    "--remap-path-prefix",
                ])
                .arg(remap);
            runner::capture(cargo, root, runner::COMPILER_LIMIT).map_err(|e| e.to_string())
        }
        .map_err(fail)?;
        if !built.success() {
            let errors = diagnostics::compiler(
                &built.stdout,
                &self.path,
                &mapping,
                plan.shared.lines().count(),
                target,
            );
            return Err(if errors.is_empty() {
                fail(format!("{}: {}", failure(&built), built.stderr))
            } else {
                errors
            });
        }
        self.mapping = mapping;
        self.built = Some(schema.clone());
        Ok(())
    }

    fn planning_errors(&self, order: &[usize]) -> CompileErrors {
        let plan = self.plan.as_ref().unwrap();
        order
            .iter()
            .filter_map(|&i| {
                plan.cells[i]
                    .parse_error
                    .as_ref()
                    .map(|e| (i, format!("{}: {e}", self.path.display())))
            })
            .collect()
    }

    fn schemas(&mut self, order: &[usize]) -> (Schemas, Schemas) {
        let plan = self.plan.as_ref().unwrap();
        let mut needed: Schemas = order.iter().map(|&i| (i, BTreeSet::new())).collect();
        for &i in order {
            for (&j, fields) in &plan.cells[i].inputs {
                needed.get_mut(&j).unwrap().extend(fields.iter().cloned());
            }
        }
        let dirty = self
            .cache
            .iter()
            .filter(|(i, fields)| needed.get(i).is_some_and(|n| !n.is_subset(fields)))
            .map(|(&i, _)| i)
            .collect();
        self.invalidate(dirty);
        let plan = self.plan.as_ref().unwrap();
        let mut preferred = Schemas::new();
        for (&i, required) in &mut needed {
            if let Some(cached) = self.cache.get(&i) {
                preferred.insert(i, cached.clone());
                *required = cached.clone();
            } else {
                preferred.insert(i, plan.cells[i].exports.clone());
            }
        }
        (preferred, needed)
    }

    fn record_errors(&mut self, errors: CompileErrors, message: &str) -> Vec<Value> {
        errors
            .into_iter()
            .map(|(i, text)| {
                self.logs.insert(
                    i,
                    json!({
                        "stdout":"",
                        "stderr":clip(&text),
                        "error":format!("Cell {}: {message}", i + 1),
                    }),
                );
                json!({"cell":i+1,"status":"failed"})
            })
            .collect()
    }

    fn run(&mut self, target: usize) -> Result<Value, String> {
        let plan = self.plan.as_ref().ok_or("Missing notebook")?;
        let cell = plan.cells.get(target).ok_or("Cell does not exist")?;
        if cell.markdown.is_some() {
            return Err("Markdown cells are rendered, not executed.".into());
        }
        if self.resident.is_active() {
            return self.run_resident(target);
        }
        let order = plan.order(target);
        self.invalidate(BTreeSet::from([target]));
        let planning_errors = self.planning_errors(&order);
        if !planning_errors.is_empty() {
            return Ok(json!(
                self.record_errors(planning_errors, "Cannot prepare Rust cell.")
            ));
        }
        let (preferred, required) = self.schemas(&order);
        let first = self.build(&preferred, target);
        let result = if first.is_err() && preferred != required {
            // A later consumer might want to serialize an otherwise usable
            // local (e.g. a borrow). Retry without any optional exports.
            self.build(&required, target)
        } else {
            first
        };
        if let Err(errors) = result {
            return Ok(json!(self.record_errors(errors, "Rust compilation failed.")));
        }
        Ok(json!(self.execute(&order)))
    }

    fn run_resident(&mut self, target: usize) -> Result<Value, String> {
        self.invalidate(BTreeSet::from([target]));
        let p = self.plan.as_ref().ok_or("Missing notebook")?;
        let c = &p.cells[target];
        if let Err(error) = native::validate_marker(&p.original) {
            return Ok(json!(self.record_errors(
                BTreeMap::from([(target, error)]),
                "Check the Native Rust device marker."
            )));
        }
        if let Some(error) = c.parse_error.clone() {
            return Ok(json!(self.record_errors(
                BTreeMap::from([(target, error)]),
                "Cannot prepare native Rust cell."
            )));
        }
        let kernel = self.kernel.as_ref();
        let path = &self.path;
        let setup = || match kernel {
            Some(kernel) => kernel.native_project(),
            None => Ok(kernel::NativeProject::standalone(
                path.parent().unwrap_or(Path::new(".")),
            )),
        };
        match self.resident.execute(target, p, path, setup) {
            Ok((stdout, stderr)) => {
                let output = json!({"stdout":clip(&stdout),"stderr":clip(&stderr),"error":null});
                self.logs.insert(target, output.clone());
                self.history.insert(
                    target,
                    (c.label.clone(), json!({"output":output,"values":null})),
                );
                Ok(json!([{"cell":target+1,"status":"ran"}]))
            }
            Err(error) => Ok(json!(self.record_errors(
                BTreeMap::from([(target, format!("{error}\n"))]),
                "Native Rust cell did not complete."
            ))),
        }
    }

    fn run_with_prerequisites(&mut self, target: usize) -> Result<Value, String> {
        if !self.resident.is_active() {
            return Err("This explicit action is for native Rust notebooks.".into());
        }
        let plan = self.plan.as_ref().ok_or("Missing notebook")?;
        if plan.cells[target].markdown.is_some() {
            return Err("Markdown cells are rendered, not executed.".into());
        }
        let mut activity = Vec::new();
        for cell in plan.order(target) {
            if cell != target && self.resident.is_current(cell) {
                activity.push(json!({"cell":cell+1,"status":"reused"}));
                continue;
            }
            let result = self.run_resident(cell)?;
            let actions = result.as_array().ok_or("Missing cell activity")?;
            activity.extend(actions.iter().cloned());
            if actions.iter().any(|a| a["status"] == "failed") {
                break;
            }
        }
        Ok(json!(activity))
    }

    fn run_all(&mut self) -> Result<Value, String> {
        let plan = self.plan.as_ref().ok_or("Missing notebook")?;
        let order = plan
            .cells
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.markdown.is_none().then_some(i))
            .collect::<Vec<_>>();
        let Some(&first) = order.first() else {
            return Ok(json!([]));
        };
        self.invalidate(order.iter().copied().collect());
        if !self.resident.is_active() && self.planning_errors(&order).is_empty() {
            let (preferred, _) = self.schemas(&order);
            if self.build(&preferred, first).is_ok() {
                return Ok(json!(self.execute(&order)));
            }
        }
        // Valid and successfully executed entries remain available even if a
        // later cell cannot compile. Report the first blocking cell in order.
        let mut activity = Vec::new();
        for i in order {
            let result = self.run(i)?;
            let actions = result.as_array().ok_or("Missing cell activity")?;
            activity.extend(actions.iter().filter(|a| a["status"] != "reused").cloned());
            if actions.iter().any(|a| a["status"] == "failed") {
                break;
            }
        }
        Ok(json!(activity))
    }

    fn execute(&mut self, order: &[usize]) -> Vec<Value> {
        let mut activity = Vec::new();
        let schema = self.built.as_ref().unwrap().clone();
        let shared_lines = self.plan.as_ref().unwrap().shared.lines().count();
        for &i in order {
            if self.cache.contains_key(&i) {
                activity.push(json!({"cell":i+1,"status":"reused"}));
                continue;
            }
            let executable = self
                .kernel
                .as_ref()
                .map(kernel::Kernel::binary)
                .unwrap_or_else(|| {
                    self.base
                        .0
                        .join("target/debug")
                        .join(format!("rnb-auto-worker{}", std::env::consts::EXE_SUFFIX))
                });
            let mut program = Command::new(executable);
            let seconds = std::env::var("RNB_CELL_TIMEOUT_SECS")
                .ok()
                .and_then(|x| x.parse::<u64>().ok())
                .filter(|&n| n > 0)
                .unwrap_or(120);
            program
                .current_dir(self.path.parent().unwrap_or(Path::new(".")))
                .arg(self.base.0.join("cache"))
                .arg(i.to_string());
            let stage = match runner::capture(program, &self.base.0, Duration::from_secs(seconds)) {
                Ok(stage) => stage,
                Err(error) => {
                    activity.extend(self.record_errors(
                        BTreeMap::from([(i, error.to_string())]),
                        "Could not start Rust cell.",
                    ));
                    break;
                }
            };
            let succeeded = stage.success() && self.cache_file(i).is_file();
            let status = if succeeded { "ran" } else { "failed" };
            let detail = if succeeded {
                None
            } else if stage.success() {
                Some(format!("Cell {} exited without producing a result.", i + 1))
            } else {
                Some(format!("Cell {}: {}", i + 1, failure(&stage)))
            };
            self.logs.insert(
                i,
                json!({"stdout":clip(&stage.stdout),"stderr":clip(&diagnostics::map_runtime(&stage.stderr,&self.path,&self.mapping,shared_lines)),"error":detail}),
            );
            activity.push(json!({"cell":i+1,"status":status}));
            if !succeeded {
                let _ = fs::remove_file(self.cache_file(i));
                break;
            }
            self.cache.insert(i, schema[&i].clone());
            let cell = &self.plan.as_ref().unwrap().cells[i];
            self.history.insert(
                i,
                (
                    cell.label.clone(),
                    json!({"output":self.logs.get(&i),"values":self.preview(i)}),
                ),
            );
        }
        activity
    }

    fn preview(&self, i: usize) -> Value {
        if let Some(fields) = self.cache.get(&i).filter(|s| !s.is_empty()) {
            fs::metadata(self.cache_file(i))
                .ok()
                .map(|m| {
                    if m.len() <= 16384 {
                        let values = fs::read(self.cache_file(i))
                            .ok()
                            .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok());
                        values
                            .map(|vs| json!(fields.iter().zip(vs).collect::<BTreeMap<_, _>>()))
                            .unwrap_or(Value::Null)
                    } else {
                        json!({"preview":"Value exceeds 16 KiB; cached in full."})
                    }
                })
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        }
    }

    fn state(&self) -> Value {
        let cells: Vec<_> = self
            .plan
            .iter()
            .flat_map(|plan| plan.cells.iter())
            .enumerate()
            .map(|(i, c)| {
                let cached = self.cache.contains_key(&i) || self.resident.is_current(i);
                let preview = self.preview(i);
                let last = self.history.get(&i).filter(|(label,_)| label == &c.label).map(|(_,value)|value);
                json!({"number":i+1,"label":c.label,"line":c.line,"code":c.code,
                "deps":c.inputs.keys().map(|i|i+1).collect::<Vec<_>>(),"exports":c.exports,
                "inputs":c.inputs.iter().map(|(i, names)|(i+1,names)).collect::<BTreeMap<_,_>>(),
                "parse_error":c.parse_error,
                "cached":cached,"resident_stats":self.resident.is_active().then(||self.resident.metrics(i)),"values":preview,"output":self.logs.get(&i),
                "last":last,"stale":!cached && last.is_some(),"edit_from":c.edit_from,"edit_to":c.edit_to,
                "kind":if c.markdown.is_some(){"markdown"}else{"rust"},"markdown":c.markdown})
            })
            .collect();
        json!({"cells":cells,"diagnostics":self.diagnostics,"resident":self.resident.description()})
    }

    pub(crate) fn dispatch(&mut self, cmd: Value) -> Value {
        let result = self.action(cmd);
        let mut state = self.state();
        match result {
            Ok(activity) => {
                state["ok"] = json!(true);
                state["activity"] = activity;
            }
            Err(error) => {
                state["ok"] = json!(false);
                state["error"] = json!(error);
            }
        }
        state
    }

    fn action(&mut self, cmd: Value) -> Result<Value, String> {
        self.refresh(cmd["expected_source"].as_str())?;
        let i = || -> Result<usize, String> {
            cmd["cell"]
                .as_u64()
                .and_then(|x| usize::try_from(x).ok())
                .and_then(|x| x.checked_sub(1))
                .filter(|&x| x < self.plan.as_ref().unwrap().cells.len())
                .ok_or_else(|| "Cell does not exist".into())
        };
        match cmd["action"].as_str() {
            Some("state") => Ok(Value::Null),
            Some("run") => self.run(i()?),
            Some("run_all") => self.run_all(),
            Some("run_with_prerequisites") => self.run_with_prerequisites(i()?),
            Some("invalidate") => {
                self.invalidate(BTreeSet::from([i()?]));
                Ok(Value::Null)
            }
            Some("reset") => {
                self.history.clear();
                self.resident.reset();
                self.invalidate((0..self.plan.as_ref().unwrap().cells.len()).collect());
                Ok(Value::Null)
            }
            _ => Err("Unknown action".into()),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(kernel) = &self.kernel {
            kernel.clean_outputs();
        }
    }
}

pub fn engine(path: &Path, recipe: Option<&Path>) -> Result<(), String> {
    let mut session = Session::new(path, recipe)?;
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
