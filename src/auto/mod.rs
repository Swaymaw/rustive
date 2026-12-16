mod kernel;
mod neighbors;
mod plan;
use crate::{failure, runner};
use plan::Plan;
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
serde_json = { version = "=1.0.149", features = ["float_roundtrip"] }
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

fn map_lines(text: &str, path: &Path, lines: &[(usize, usize, usize)]) -> String {
    let prefix = "generated-cell-wrapper.rs:";
    let mut rest = text;
    let mut mapped = String::new();
    while let Some((head, tail)) = rest.split_once(prefix) {
        mapped.push_str(head);
        let size = tail.bytes().take_while(u8::is_ascii_digit).count();
        if let Some(n) = tail[..size]
            .parse::<usize>()
            .ok()
            .filter(|_| tail[size..].starts_with(':'))
        {
            if let Some(&(start, _, original)) = lines.iter().find(|&&(s, e, _)| s <= n && n < e) {
                mapped.push_str(&format!("{}:{}", path.display(), original + n - start));
                rest = &tail[size..];
                continue;
            }
        }
        mapped.push_str(prefix);
        rest = tail;
    }
    mapped.push_str(rest);
    mapped
}

pub(crate) struct Session {
    path: PathBuf,
    kernel: Option<kernel::Kernel>,
    history: BTreeMap<usize, (String, Value)>,
    base: runner::Scratch,
    plan: Option<Plan>,
    built: bool,
    linked: Option<u64>,
    cache: BTreeSet<usize>,
    logs: BTreeMap<usize, Value>,
    diagnostics: String,
    mapping: Vec<(usize, usize, usize)>,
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
            built: false,
            linked: None,
            cache: BTreeSet::new(),
            logs: BTreeMap::new(),
            diagnostics: String::new(),
            mapping: Vec::new(),
        })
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
        let same = self.plan.as_ref().is_some_and(|p| p.original == src);
        if same && self.linked.is_none() {
            return Ok(());
        }
        let (_, paths) = neighbors::link(&src, &self.path)?;
        let linked = (!paths.is_empty())
            .then(|| neighbors::stamp(&paths))
            .transpose()?;
        if same {
            if self.linked != linked {
                self.invalidate(self.cache.clone());
                self.built = false;
                self.diagnostics.clear();
            }
            self.linked = linked;
            return Ok(());
        }
        let dependencies_changed = self.linked != linked;
        self.linked = linked;
        let plan = Plan::parse(src)?;
        if plan.cells.len() > 128 {
            return Err("At most 128 cells are supported".into());
        }
        if let Some(previous) = &self.plan {
            let clear = dependencies_changed
                || previous.shared_key != plan.shared_key
                || previous.cells.len() != plan.cells.len();
            let dirty = previous
                .cells
                .iter()
                .enumerate()
                .filter(|(i, old)| {
                    clear || {
                        let new = &plan.cells[*i];
                        old.code != new.code
                            || old.exports != new.exports
                            || old.inputs != new.inputs
                    }
                })
                .map(|(i, _)| i)
                .collect();
            self.invalidate(dirty);
        }
        self.built = false;
        self.diagnostics.clear();
        self.plan = Some(plan);
        Ok(())
    }

    fn build(&mut self) -> Result<(), String> {
        if self.built {
            return Ok(());
        }
        let plan = self.plan.as_ref().unwrap();
        let root = &self.base.0;
        let (original_snapshot, _) = neighbors::link(&plan.original, &self.path)?;
        if let Some(kernel) = &self.kernel {
            fs::write(root.join("src/original.rs"), &original_snapshot)
                .map_err(|e| e.to_string())?;
            let checked = kernel.compile(root, true, &self.path)?;
            self.diagnostics = checked.stderr.clone();
            if !checked.success() {
                return Err("The .rs file did not compile in the selected Cargo kernel.".into());
            }
        } else {
            let mut native =
                Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
            // Check the exact snapshot the graph used, but keep it private; never
            // run the original main or write Cargo output beside the notebook.
            let original = root.join("standalone.rs");
            fs::write(&original, &original_snapshot).map_err(|e| e.to_string())?;
            let mut main_remap = original.as_os_str().to_os_string();
            main_remap.push("=");
            main_remap.push(&self.path);
            native
                .args([
                    "--edition=2021",
                    "--crate-name",
                    "rnb_standalone",
                    "--emit=metadata",
                    "--remap-path-prefix",
                ])
                .arg(main_remap)
                .arg(&original)
                .arg("-o")
                .arg(root.join("standalone.rmeta"));
            let checked =
                runner::capture(native, root, runner::COMPILER_LIMIT).map_err(|e| e.to_string())?;
            self.diagnostics = checked.stderr.clone();
            if !checked.success() {
                return Err("The .rs file did not compile as standalone Rust.".into());
            }
        }
        let (generated, mapping) = plan.generate(self.kernel.is_some());
        self.mapping = mapping;
        let (generated, _) = neighbors::link(&generated, &self.path)?;
        fs::write(root.join("src/main.rs"), generated).map_err(|e| e.to_string())?;
        let built = if let Some(kernel) = &self.kernel {
            kernel.compile(root, false, &self.path)?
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
                    "--",
                    "--remap-path-prefix",
                ])
                .arg(remap);
            runner::capture(cargo, root, runner::COMPILER_LIMIT).map_err(|e| e.to_string())?
        };
        self.diagnostics
            .push_str(&map_lines(&built.stderr, &self.path, &self.mapping));
        if !built.success() {
            return Err("The source compiles, but the cell wrapper does not. Use owned JSON-compatible bindings across cells, and rebind rather than mutating an imported value. See the compiler diagnostics.".into());
        }
        self.built = true;
        Ok(())
    }

    fn run(&mut self, target: usize) -> Result<Value, String> {
        let plan = self.plan.as_ref().ok_or("Missing notebook")?;
        let cell = plan.cells.get(target).ok_or("Cell does not exist")?;
        if cell.markdown.is_some() {
            return Err("Markdown cells are rendered, not executed.".into());
        }
        self.build()?;
        let order = self.plan.as_ref().unwrap().order(target);
        self.invalidate(BTreeSet::from([target]));
        self.execute(order)
    }

    fn run_all(&mut self) -> Result<Value, String> {
        let plan = self.plan.as_ref().ok_or("Missing notebook")?;
        let order = plan
            .cells
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.markdown.is_none().then_some(i))
            .collect::<Vec<_>>();
        if order.is_empty() {
            return Ok(json!([]));
        }
        self.build()?;
        self.invalidate(order.iter().copied().collect());
        self.execute(order)
    }

    fn execute(&mut self, order: Vec<usize>) -> Result<Value, String> {
        let mut activity = Vec::new();
        for i in order {
            if self.cache.contains(&i) {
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
                .current_dir(self.path.parent().ok_or("No notebook folder")?)
                .arg(self.base.0.join("cache"))
                .arg(i.to_string());
            let stage = runner::capture(program, &self.base.0, Duration::from_secs(seconds))
                .map_err(|e| e.to_string())?;
            let succeeded = stage.success() && self.cache_file(i).is_file();
            let status = if succeeded { "ran" } else { "failed" };
            let detail = if succeeded {
                None
            } else {
                Some(format!("Cell {}: {}", i + 1, failure(&stage)))
            };
            self.logs.insert(
                i,
                json!({"stdout":clip(&stage.stdout),"stderr":clip(&map_lines(&stage.stderr,&self.path,&self.mapping)),"error":detail}),
            );
            activity.push(json!({"cell":i+1,"status":status}));
            if !succeeded {
                let _ = fs::remove_file(self.cache_file(i));
                break;
            }
            self.cache.insert(i);
            let cell = &self.plan.as_ref().unwrap().cells[i];
            self.history.insert(
                i,
                (
                    cell.label.clone(),
                    json!({"output":self.logs.get(&i),"values":self.preview(i,cell)}),
                ),
            );
        }
        Ok(json!(activity))
    }

    fn preview(&self, i: usize, c: &plan::Cell) -> Value {
        if !c.exports.is_empty() {
            fs::metadata(self.cache_file(i))
                .ok()
                .map(|m| {
                    if m.len() <= 16384 {
                        let values = fs::read(self.cache_file(i))
                            .ok()
                            .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok());
                        values
                            .map(|vs| json!(c.exports.iter().zip(vs).collect::<BTreeMap<_, _>>()))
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
                let cached = self.cache.contains(&i);
                let preview = if cached { self.preview(i,c) } else { Value::Null };
                let last = self.history.get(&i).filter(|(label,_)| label == &c.label).map(|(_,value)|value);
                json!({"number":i+1,"label":c.label,"line":c.line,"code":c.code,
                "deps":c.inputs.keys().map(|i|i+1).collect::<Vec<_>>(),"exports":c.exports,
                "cached":cached,"values":preview,"output":self.logs.get(&i),
                "last":last,"stale":!cached && last.is_some(),"edit_from":c.edit_from,"edit_to":c.edit_to,
                "kind":if c.markdown.is_some(){"markdown"}else{"rust"},"markdown":c.markdown})
            })
            .collect();
        json!({"cells":cells,"diagnostics":self.diagnostics})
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
            Some("invalidate") => {
                self.invalidate(BTreeSet::from([i()?]));
                Ok(Value::Null)
            }
            Some("reset") => {
                self.history.clear();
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
