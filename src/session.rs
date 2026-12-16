use crate::{failure, graph::Graph, plain, runner, section};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const VALUE_LIMIT: u64 = 64 * 1024 * 1024;
const PREVIEW: usize = 320;
const WORKER_MANIFEST: &str = r#"
[package]
name = "rnb-worker"
version = "0.0.0"
edition = "2021"

[dependencies]
serde_json = { version = "=1.0.149", features = ["float_roundtrip"] }
"#;

pub fn read_graph(path: &Path) -> Result<Option<Graph>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Graph::parse(raw).map_err(|e| format!("{}: {e}", path.display()))
}

struct Worker {
    scratch: runner::Scratch,
    compiled_source: Option<String>,
}
impl Worker {
    fn new() -> Result<Self, String> {
        let scratch =
            runner::Scratch::new().map_err(|e| format!("Creating worker directory: {e}"))?;
        fs::create_dir(scratch.0.join("src"))
            .and_then(|_| fs::write(scratch.0.join("Cargo.toml"), WORKER_MANIFEST))
            .map_err(|e| format!("Preparing worker: {e}"))?;
        Ok(Self {
            scratch,
            compiled_source: None,
        })
    }

    fn build(&mut self, graph: &Graph, original: &Path, styled: bool) -> Result<(), String> {
        if self.compiled_source.as_deref() == Some(&graph.source) {
            return Ok(());
        }
        self.compiled_source = None;
        let root = &self.scratch.0;
        fs::write(root.join("src/main.rs"), graph.worker_source())
            .map_err(|e| format!("Writing worker: {e}"))?;
        let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        let mut remap = OsString::from("src/main.rs=");
        remap.push(original);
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
        let result = runner::capture(cargo, root, runner::COMPILER_LIMIT)
            .map_err(|e| format!("Could not start Cargo: {e}"))?;
        section("compiler stdout", &result.stdout, "36", styled);
        section("compiler diagnostics", &result.stderr, "33", styled);
        if !result.success() {
            return Err(format!("Worker build failed: {}. The runner and worker must use the same Cargo crate cache.", failure(&result)));
        }
        self.compiled_source = Some(graph.source.clone());
        Ok(())
    }

    fn invoke(
        &self,
        original: &Path,
        mode: &str,
        cell: &str,
        inputs: &[&[u8]],
        styled: bool,
    ) -> Result<Vec<u8>, String> {
        let root = &self.scratch.0;
        let input = root.join("request.json");
        let output = root.join("result.json");
        let data_size = 2u64 + inputs.iter().map(|b| b.len() as u64 + 1).sum::<u64>();
        if data_size > VALUE_LIMIT {
            return Err("Cell inputs exceed the 64 MiB JSON limit".into());
        }
        let write_request = || -> std::io::Result<()> {
            let mut file = BufWriter::new(File::create(&input)?);
            if mode == "validate" {
                file.write_all(inputs[0])?;
            } else if inputs.is_empty() {
                file.write_all(b"null")?;
            } else {
                file.write_all(b"[")?;
                for (i, bytes) in inputs.iter().enumerate() {
                    if i != 0 {
                        file.write_all(b",")?;
                    }
                    file.write_all(bytes)?;
                }
                file.write_all(b"]")?;
            }
            file.flush()
        };
        let _ = fs::remove_file(&output);
        let result = (|| -> Result<Vec<u8>, String> {
            write_request().map_err(|e| format!("Writing worker request: {e}"))?;
            let mut child = Command::new(
                root.join("target/debug")
                    .join(format!("rnb-worker{}", std::env::consts::EXE_SUFFIX)),
            );
            child
                .current_dir(
                    original
                        .parent()
                        .ok_or("Notebook needs a parent directory")?,
                )
                .args([mode, cell])
                .arg(&input)
                .arg(&output);
            let seconds = std::env::var("RNB_CELL_TIMEOUT_SECS")
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|&n| n > 0)
                .unwrap_or(120);
            let stage = runner::capture(child, root, Duration::from_secs(seconds))
                .map_err(|e| format!("Starting cell {cell}: {e}"))?;
            section("stdout", &stage.stdout, "36", styled);
            section("stderr", &stage.stderr, "31", styled);
            if !stage.success() {
                return Err(format!("Cell {cell} failed: {}", failure(&stage)));
            }
            let file = File::open(&output)
                .map_err(|e| format!("Cell {cell} did not return a value: {e}"))?;
            if file.metadata().map_err(|e| e.to_string())?.len() > VALUE_LIMIT {
                return Err(format!("Cell {cell} returned more than 64 MiB of JSON"));
            }
            let mut bytes = Vec::new();
            BufReader::new(file)
                .take(VALUE_LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            if bytes.len() as u64 > VALUE_LIMIT {
                return Err("Cell value exceeds the JSON limit".into());
            }
            Ok(bytes)
        })();
        let _ = fs::remove_file(&input);
        let _ = fs::remove_file(&output);
        result
    }
}

struct Cached {
    bytes: Vec<u8>,
    overridden: bool,
}

pub struct Session {
    path: PathBuf,
    graph: Graph,
    cache: HashMap<String, Cached>,
    worker: Option<Worker>,
    styled: bool,
}

impl Session {
    pub fn new(path: &Path, graph: Graph, styled: bool) -> Self {
        Self {
            path: path.to_path_buf(),
            graph,
            cache: HashMap::new(),
            worker: None,
            styled,
        }
    }

    fn invalidate_set(&mut self, seed: HashSet<String>) -> usize {
        let mut dirty = seed;
        loop {
            let size = dirty.len();
            for cell in &self.graph.cells {
                if cell.deps.iter().any(|id| dirty.contains(id)) {
                    dirty.insert(cell.id.clone());
                }
            }
            if dirty.len() == size {
                break;
            }
        }
        let before = self.cache.len();
        self.cache.retain(|id, _| !dirty.contains(id));
        before - self.cache.len()
    }

    pub fn reload(&mut self) -> Result<(), String> {
        let new = read_graph(&self.path)?.ok_or("No cell_ functions remain in this notebook")?;
        if new.source == self.graph.source {
            return Ok(());
        }
        if new.shared_source != self.graph.shared_source {
            let count = self.cache.len();
            self.cache.clear();
            if count > 0 {
                println!("[invalidate] shared source changed ({count} cached)");
            }
        } else {
            let dirty: HashSet<_> = self
                .graph
                .cells
                .iter()
                .filter(|old| {
                    new.by_id(&old.id).is_none_or(|i| {
                        self.graph.source[old.range.clone()]
                            != new.source[new.cells[i].range.clone()]
                    })
                })
                .map(|c| c.id.clone())
                .collect();
            let n = self.invalidate_set(dirty);
            if n > 0 {
                println!("[invalidate] edited cell or dependency ({n} cached)");
            }
        }
        self.graph = new;
        Ok(())
    }

    pub fn list(&self) {
        for (i, cell) in self.graph.cells.iter().enumerate() {
            let state = self.cache.get(&cell.id).map_or("not cached", |entry| {
                if entry.overridden {
                    "override"
                } else {
                    "cached"
                }
            });
            let deps = if cell.deps.is_empty() {
                "none".to_owned()
            } else {
                cell.deps.join(", ")
            };
            println!("{:>3}  {:<20} deps: {:<25} [{state}]", i + 1, cell.id, deps);
        }
    }

    fn ensure_worker(&mut self) -> Result<(), String> {
        if self.worker.is_none() {
            self.worker = Some(Worker::new()?);
        }
        self.worker
            .as_mut()
            .unwrap()
            .build(&self.graph, &self.path, self.styled)
    }

    pub fn run(&mut self, target: &str) -> Result<(), String> {
        let target = self.graph.resolve(target)?;
        self.ensure_worker()?;
        let id = self.graph.cells[target].id.clone();
        for i in self.graph.plan(target) {
            let cell_id = self.graph.cells[i].id.clone();
            if i == target {
                self.invalidate_set(HashSet::from([cell_id.clone()]));
            } else if self.cache.contains_key(&cell_id) {
                println!("[reuse] {cell_id}");
                continue;
            }
            let cell = &self.graph.cells[i];
            let args: Vec<_> = cell
                .deps
                .iter()
                .map(|dep| self.cache[dep].bytes.as_slice())
                .collect();
            println!("[run] {}", cell.id);
            let bytes = self.worker.as_ref().unwrap().invoke(
                &self.path,
                "run",
                &cell.id,
                &args,
                self.styled,
            )?;
            self.cache.insert(
                cell_id,
                Cached {
                    bytes,
                    overridden: false,
                },
            );
        }
        self.show(&id)
    }

    pub fn set(&mut self, key: &str, json: &str) -> Result<(), String> {
        let i = self.graph.resolve(key)?;
        if !self.graph.cells[i].deps.is_empty() {
            return Err(
                "Only source cells (no dependencies) can be set; change an upstream input instead"
                    .into(),
            );
        }
        let id = self.graph.cells[i].id.clone();
        self.ensure_worker()?;
        let bytes = self.worker.as_ref().unwrap().invoke(
            &self.path,
            "validate",
            &id,
            &[json.as_bytes()],
            self.styled,
        )?;
        self.invalidate_set(HashSet::from([id.clone()]));
        self.cache.insert(
            id.clone(),
            Cached {
                bytes,
                overridden: true,
            },
        );
        self.show(&id)
    }

    pub fn show(&self, key: &str) -> Result<(), String> {
        let i = self.graph.resolve(key)?;
        let id = &self.graph.cells[i].id;
        let value = self
            .cache
            .get(id)
            .ok_or_else(|| format!("{id} is not cached"))?;
        let full = std::str::from_utf8(&value.bytes).map_err(|e| e.to_string())?;
        let preview: String = full.chars().take(PREVIEW).collect();
        let tail = if preview.len() < full.len() {
            "…"
        } else {
            ""
        };
        println!("[value {id}] {}{tail}", plain(&preview));
        Ok(())
    }

    pub fn invalidate(&mut self, key: &str) -> Result<(), String> {
        let id = self.graph.cells[self.graph.resolve(key)?].id.clone();
        let count = self.invalidate_set(HashSet::from([id.clone()]));
        println!("[invalidate] {id} ({count} cached)");
        Ok(())
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        println!("[reset] cache cleared");
    }
}
