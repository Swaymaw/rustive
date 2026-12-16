//! One compiler/toolchain generation, one child process. User values are never
//! serialized or mapped into the Workbench process.
use crate::runner;
use std::{
    collections::BTreeSet,
    env,
    ffi::OsString,
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const MAX_OUTPUT: u64 = 1024 * 1024;
const MAX_LOADED_MODULES: usize = 256;
const COMPILE_LIMIT: Duration = Duration::from_secs(180);
const BOOT_LIMIT: Duration = Duration::from_secs(10);

pub struct RunOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

pub struct Worker {
    root: PathBuf,
    toolchain_cwd: PathBuf,
    rustc: OsString,
    toolchain_identity: String,
    lib: PathBuf,
    deps: Vec<PathBuf>,
    edition: String,
    target: String,
    child: Child,
    seq: u64,
    loaded: usize,
    declaration_revisions: u64,
    output_offsets: [u64; 2],
}

impl Worker {
    /// The caller owns the directory's lifetime, and provides a projected
    /// manifest with no lib/bin entries and optional pre-seeded lockfile.
    pub fn new(
        root: &Path,
        manifest: &str,
        deps_source: &str,
        toolchain_cwd: &Path,
        notebook_cwd: &Path,
    ) -> Result<Self, String> {
        let root = root.canonicalize().map_err(string)?;
        let config: toml::Value = manifest.parse::<toml::Value>().map_err(string)?;
        let edition = config
            .get("package")
            .and_then(|p| p.get("edition"))
            .and_then(toml::Value::as_str)
            .filter(|e| matches!(*e, "2018" | "2021" | "2024"))
            .ok_or("Resident Cargo package needs an explicit 2018, 2021 or 2024 edition")?
            .to_owned();
        fs::create_dir(root.join("cells")).map_err(string)?;
        fs::write(
            root.join("Cargo.toml"),
            format!(
                "{manifest}\n\n[lib]\nname = \"__wb_env\"\npath = \"environment.rs\"\ncrate-type = [\"dylib\"]\n\n[[bin]]\nname = \"__wb_native_runner\"\npath = \"bootstrap.rs\"\n"
            ),
        ).map_err(string)?;
        fs::write(
            root.join("environment.rs"),
            format!("{}\n{deps_source}", include_str!("environment.inc")),
        )
        .map_err(string)?;
        fs::write(root.join("bootstrap.rs"), include_str!("bootstrap.inc")).map_err(string)?;

        let rustc = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let mut identify = Command::new(&rustc);
        identify.current_dir(toolchain_cwd).arg("-vV");
        let ident = captured(identify, &root, BOOT_LIMIT)?;
        let target = ident
            .lines()
            .find_map(|l| l.strip_prefix("host: "))
            .filter(|x| {
                !x.is_empty()
                    && x.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
            .ok_or("Could not identify the selected project's Rust host toolchain")?
            .to_owned();

        let mut library_path = Command::new(&rustc);
        library_path.current_dir(toolchain_cwd).args([
            "--print",
            "target-libdir",
            "--target",
            &target,
        ]);
        let rust_lib = PathBuf::from(captured(library_path, &root, BOOT_LIMIT)?.trim());

        let cargo_target = root.join("target");
        let mut build = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        build
            .current_dir(toolchain_cwd)
            .env("CARGO_TARGET_DIR", &cargo_target)
            .env("RUSTC", &rustc)
            .env_remove("RUSTC_WRAPPER")
            .env_remove("RUSTC_WORKSPACE_WRAPPER")
            .env_remove("RUSTFLAGS")
            .env(
                "CARGO_ENCODED_RUSTFLAGS",
                "-C\x1fprefer-dynamic\x1f-C\x1fpanic=unwind",
            )
            .args([
                "build",
                "--offline",
                "--message-format=json",
                "--manifest-path",
            ])
            .arg(root.join("Cargo.toml"))
            .args(["--lib", "--bin", "__wb_native_runner", "--target", &target]);
        let artifacts = captured(build, &root, COMPILE_LIMIT)?;

        let debug = cargo_target.join(&target).join("debug");
        let mut deps = BTreeSet::from([debug.join("deps"), cargo_target.join("debug/deps")]);
        // Recent Cargo versions can put dependencies under per-unit build
        // directories instead of a shared deps directory. Consume its emitted
        // path manifest to find actual rlibs, rmeta and proc macro libraries.
        for artifact in artifacts
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        {
            if artifact["reason"] != "compiler-artifact" {
                continue;
            }
            if let Some(filenames) = artifact["filenames"].as_array() {
                for path in filenames
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(Path::new)
                {
                    if path.is_absolute() && path.starts_with(&cargo_target) {
                        if let Some(dir) = path.parent() {
                            deps.insert(dir.to_path_buf());
                        }
                    }
                }
            }
        }
        let deps: Vec<_> = deps.into_iter().filter(|d| d.is_dir()).collect();
        let lib = debug.join(library_name("__wb_env"));
        if !lib.is_file() {
            return Err(format!(
                "Missing compiled Rust environment: {}",
                lib.display()
            ));
        }
        let binary = debug.join(format!("__wb_native_runner{}", env::consts::EXE_SUFFIX));
        let mut process = Command::new(binary);
        process
            .current_dir(notebook_cwd)
            .arg(&root)
            .arg(std::process::id().to_string())
            .stdin(Stdio::null())
            .stdout(File::create(root.join("runtime.out")).map_err(string)?)
            .stderr(File::create(root.join("runtime.err")).map_err(string)?);
        let key = if cfg!(target_os = "macos") {
            "DYLD_LIBRARY_PATH"
        } else if cfg!(windows) {
            "PATH"
        } else {
            "LD_LIBRARY_PATH"
        };
        let inherited = env::var_os(key);
        let cell_dir = root.join("cells");
        let paths = [debug.as_path(), rust_lib.as_path(), cell_dir.as_path()]
            .into_iter()
            .map(Path::to_path_buf)
            .chain(deps.iter().cloned())
            .chain(inherited.as_ref().into_iter().flat_map(env::split_paths));
        process.env(key, env::join_paths(paths).map_err(string)?);
        let child = process.spawn().map_err(string)?;
        let mut worker = Self {
            root,
            toolchain_cwd: toolchain_cwd.to_owned(),
            rustc,
            toolchain_identity: ident,
            lib,
            deps,
            edition,
            target,
            child,
            seq: 1,
            loaded: 0,
            declaration_revisions: 0,
            output_offsets: [0, 0],
        };
        worker.wait_for("ready", BOOT_LIMIT)?;
        Ok(worker)
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn compile_declarations(&mut self, source: &str) -> Result<PathBuf, String> {
        // Libraries already used by a cell remain loaded. Bound the number
        // of compiled revisions in the worker just as we bound cell modules.
        if self.declaration_revisions >= 256 {
            return Err("Native session reached its declaration revision limit. Reset the kernel to continue.".into());
        }
        let revision = self.declaration_revisions;
        let path = self.compile(&format!("__wb_defs_{revision}"), source, None)?;
        self.declaration_revisions += 1;
        Ok(path)
    }

    pub fn run(&mut self, source: &str, defs: Option<&Path>) -> Result<RunOutput, String> {
        if !self.alive() {
            return Err(
                "The resident worker stopped. Reset it, then run the required earlier cells."
                    .into(),
            );
        }
        if self.loaded >= MAX_LOADED_MODULES {
            return Err("Native session reached its 256-module limit. Restart it before compiling more cells.".into());
        }
        let mut identify = Command::new(&self.rustc);
        identify.current_dir(&self.toolchain_cwd).arg("-vV");
        if captured(identify, &self.root, BOOT_LIMIT)? != self.toolchain_identity {
            return Err(
                "Rust toolchain changed. Restart the native session before compiling another cell."
                    .into(),
            );
        }
        let name = format!("__wb_cell_{}", self.seq);
        self.compile(&name, source, defs)?;
        self.loaded += 1;
        self.request("run")
    }

    fn compile(&self, name: &str, source: &str, defs: Option<&Path>) -> Result<PathBuf, String> {
        let cells = self.root.join("cells");
        let module = cells.join(library_name(name));
        let path = cells.join(format!("{name}.rs"));
        fs::write(&path, source).map_err(string)?;
        if module.exists() {
            fs::remove_file(&module).map_err(string)?;
        }
        let mut cargo_extern = OsString::from("__wb_env=");
        cargo_extern.push(&self.lib);
        let mut remap = path.clone().into_os_string();
        remap.push("=generated-cell-wrapper.rs");
        let mut compile = Command::new(&self.rustc);
        compile
            .current_dir(&self.toolchain_cwd)
            .args([
                "--crate-name",
                name,
                "--edition",
                &self.edition,
                "--crate-type",
                "dylib",
            ])
            .args([
                "--target",
                &self.target,
                "-C",
                "prefer-dynamic",
                "-C",
                "panic=unwind",
                "--extern",
            ])
            .arg(cargo_extern)
            .args(["--error-format=json", "--remap-path-prefix"])
            .arg(remap)
            .arg("-o")
            .arg(&module)
            .arg(&path);
        for dir in &self.deps {
            let mut search = OsString::from("dependency=");
            search.push(dir);
            compile.arg("-L").arg(search);
        }
        if let Some(defs) = defs {
            let mut declaration_extern = OsString::from("__wb_defs=");
            declaration_extern.push(defs);
            compile.arg("--extern").arg(declaration_extern);
        }
        captured(compile, &self.root, COMPILE_LIMIT)?;
        Ok(module)
    }

    pub fn forget(&mut self, cells: &[usize]) -> Result<(), String> {
        if cells.is_empty() {
            return Ok(());
        }
        let mut cmd = "forget".to_owned();
        for cell in cells {
            use std::fmt::Write;
            let _ = write!(cmd, " {cell}");
        }
        let outcome = self.request(&cmd)?;
        if outcome.status != 0 {
            return Err(format!(
                "Could not retire resident values: {}",
                outcome.stderr
            ));
        }
        Ok(())
    }

    fn command(&mut self, cmd: &str) -> Result<(), String> {
        if !self.alive() {
            return Err("The resident worker stopped. Reset it before continuing.".into());
        }
        let temp = self.root.join("request.tmp");
        fs::write(&temp, format!("{} {cmd}", self.seq)).map_err(string)?;
        fs::rename(temp, self.root.join("request")).map_err(string)
    }

    fn request(&mut self, cmd: &str) -> Result<RunOutput, String> {
        self.command(cmd)?;
        let complete = format!("complete-{}", self.seq);
        self.wait_for(&complete, Duration::from_secs(120))?;
        let complete = self.root.join(complete);
        let status = fs::read_to_string(&complete)
            .map_err(string)?
            .trim()
            .parse::<i32>()
            .map_err(string)?;
        fs::remove_file(complete).map_err(string)?;
        self.seq = self
            .seq
            .checked_add(1)
            .ok_or("Too many requests in this resident worker")?;
        Ok(RunOutput {
            status,
            stdout: self.read_output(0)?,
            stderr: self.read_output(1)?,
        })
    }

    fn output_path(&self, i: usize) -> PathBuf {
        self.root
            .join(if i == 0 { "runtime.out" } else { "runtime.err" })
    }

    fn read_output(&mut self, i: usize) -> Result<String, String> {
        let mut file = File::open(self.output_path(i)).map_err(string)?;
        let start = self.output_offsets[i];
        self.output_offsets[i] = file.metadata().map_err(string)?.len();
        file.seek(SeekFrom::Start(start)).map_err(string)?;
        let mut bytes = Vec::new();
        file.take(MAX_OUTPUT)
            .read_to_end(&mut bytes)
            .map_err(string)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn wait_for(&mut self, file: &str, limit: Duration) -> Result<(), String> {
        let path = self.root.join(file);
        let now = Instant::now();
        loop {
            let too_big = [0, 1].into_iter().any(|i| {
                fs::metadata(self.output_path(i))
                    .map(|m| m.len().saturating_sub(self.output_offsets[i]) > MAX_OUTPUT)
                    .unwrap_or(false)
            });
            if too_big || now.elapsed() >= limit {
                self.terminate();
                return Err(if too_big {
                    "Resident cell exceeded the output limit; worker reset required".into()
                } else {
                    "Resident worker timed out; worker reset required".into()
                });
            }
            if path.is_file() {
                return Ok(());
            }
            if let Some(status) = self.child.try_wait().map_err(string)? {
                let stderr = self.read_output(1).unwrap_or_default();
                return Err(format!(
                    "Resident child exited ({status}); worker reset required\n{stderr}"
                ));
            }
            thread::sleep(Duration::from_millis(4));
        }
    }

    fn terminate(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.command("quit").is_ok() {
            let started = Instant::now();
            while self.alive() && started.elapsed() < Duration::from_millis(750) {
                thread::sleep(Duration::from_millis(5));
            }
        }
        self.terminate();
    }
}

fn captured(command: Command, root: &Path, timeout: Duration) -> Result<String, String> {
    let output = runner::capture(command, root, timeout).map_err(string)?;
    if output.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "{}{}{}",
            output.stop.map(|x| format!("{x}\n")).unwrap_or_default(),
            output.stderr,
            output.stdout,
        ))
    }
}

fn library_name(name: &str) -> String {
    format!(
        "{}{name}{}",
        env::consts::DLL_PREFIX,
        env::consts::DLL_SUFFIX
    )
}

fn string(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod declaration_tests {
    use super::*;

    fn code(statements: &str) -> String {
        format!(
            r#"#[unsafe(no_mangle)]
pub unsafe extern "C" fn __wb_run(state: *mut ::std::ffi::c_void) -> i32 {{
    let state = unsafe {{ &mut *state.cast::<__wb_env::State>() }};
    {statements}
    0
}}"#
        )
    }

    #[test]
    fn revisions_share_identity_within_revision_without_restarting_worker() {
        let scratch = runner::Scratch::new().unwrap();
        let cwd = std::env::current_dir().unwrap();
        let mut worker = Worker::new(
            &scratch.0,
            "[package]\nname = \"wb-definition-probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\nautobins = false",
            "pub mod __deps {}",
            &cwd,
            &scratch.0,
        ).unwrap();
        fs::write(scratch.0.join("input.txt"), "ABC").unwrap();

        let source = |tag: &str| {
            format!(
            "pub use std::path::PathBuf; pub struct Config(pub PathBuf); impl Config {{ pub fn describe(&self) -> String {{ format!(\"{{}}:{tag}\", self.0.display()) }} }}"
        )
        };
        let v1 = worker.compile("__wb_defs_a", &source("old"), None).unwrap();
        let result = worker
            .run(
                &code(
                    r#"
            use __wb_defs::{Config, PathBuf};
            let mut file = std::fs::File::open("input.txt").unwrap();
            let mut bytes = [0];
            std::io::Read::read_exact(&mut file, &mut bytes).unwrap();
            println!("first:{}", bytes[0] as char);
            state.put(1, Box::new(file));
            state.put(2, Box::new(Config(PathBuf::from("data"))));
        "#,
                ),
                Some(&v1),
            )
            .unwrap();
        assert_eq!(result.stdout.trim(), "first:A");

        let read_config =
            code(r#"println!("{}", state.get::<__wb_defs::Config>(2).unwrap().describe());"#);
        assert_eq!(
            worker.run(&read_config, Some(&v1)).unwrap().stdout.trim(),
            "data:old"
        );

        assert!(worker
            .compile("__wb_defs_broken", "pub struct Config(pub Missing);", None)
            .is_err());
        assert_eq!(
            worker.run(&read_config, Some(&v1)).unwrap().stdout.trim(),
            "data:old"
        );

        let v2 = worker.compile("__wb_defs_b", &source("new"), None).unwrap();
        let out = worker
            .run(
                &code(
                    r#"
            assert!(state.get::<__wb_defs::Config>(2).is_none());
            let mut file = state.take(1).unwrap().downcast::<std::fs::File>().unwrap();
            let mut bytes = [0];
            std::io::Read::read_exact(&mut file, &mut bytes).unwrap();
            println!("after-edit:{}", bytes[0] as char);
            state.put(1, file);
            state.put(2, Box::new(__wb_defs::Config(__wb_defs::PathBuf::from("data"))));
        "#,
                ),
                Some(&v2),
            )
            .unwrap();
        assert_eq!(out.stdout.trim(), "after-edit:B");
        assert_eq!(
            worker.run(&read_config, Some(&v2)).unwrap().stdout.trim(),
            "data:new"
        );
    }
}
