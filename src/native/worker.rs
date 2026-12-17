//! One compiler/toolchain generation, one child process. User values are never
//! serialized or mapped into the Workbench process.
use crate::runner;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env,
    ffi::OsString,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

const MAX_OUTPUT: u64 = 1024 * 1024;
const MAX_LOADED_MODULES: usize = 256;
const MAX_DECLARATION_REVISIONS: u64 = 256;
const COMPILE_LIMIT: Duration = Duration::from_secs(180);
const ENVIRONMENT_LIMIT: Duration = Duration::from_secs(60 * 60);
const PROBE_LIMIT: Duration = Duration::from_secs(20);
const FORGET_LIMIT: Duration = Duration::from_secs(30);
const CACHE_RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);
pub const INTERRUPTED: &str =
    "Interrupted. A stopped compile keeps live values; a stopped run resets the native session.";

pub struct RunOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

/// The Cargo environment a worker compiles cells against.
pub struct Environment<'a> {
    /// A package manifest with dependencies but no lib/bin targets.
    pub manifest: &'a str,
    /// Source of the `__deps` module re-exporting dependencies.
    pub deps_source: &'a str,
    /// The project's lockfile, used to seed a new environment.
    pub lock: Option<&'a Path>,
    /// Directory whose toolchain (rust-toolchain files) is used.
    pub toolchain_cwd: &'a Path,
}

pub struct Worker {
    root: PathBuf,
    toolchain_cwd: PathBuf,
    rustc: PathBuf,
    rustc_stamp: (Option<SystemTime>, u64),
    lib: PathBuf,
    deps: Vec<PathBuf>,
    edition: String,
    target: String,
    child: Child,
    stdin: Option<ChildStdin>,
    seq: u64,
    modules: u64,
    loaded: usize,
    declaration_revisions: u64,
    output_offsets: [u64; 2],
    cancel: Arc<AtomicBool>,
    run_limit: Option<Duration>,
}

impl Worker {
    /// Build (or reuse from `cache`) the dependency environment and start a
    /// worker whose private files live in `root`. The caller owns `root`.
    pub fn new(
        root: &Path,
        cache: &Path,
        environment: &Environment,
        notebook_cwd: &Path,
        cancel: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let root = root.canonicalize().map_err(string)?;
        let config: toml::Value = environment.manifest.parse().map_err(string)?;
        let edition = config
            .get("package")
            .and_then(|p| p.get("edition"))
            .and_then(toml::Value::as_str)
            .filter(|e| matches!(*e, "2018" | "2021" | "2024"))
            .ok_or("Resident Cargo package needs an explicit 2018, 2021 or 2024 edition")?
            .to_owned();
        let toolchain = Toolchain::resolve(environment.toolchain_cwd, &root)?;

        // The dependency build is keyed by everything that affects its output,
        // so sessions and restarts share it instead of rebuilding.
        let manifest = format!(
            "{}\n\n[lib]\nname = \"__wb_env\"\npath = \"environment.rs\"\ncrate-type = [\"dylib\"]\n\n[[bin]]\nname = \"__wb_native_runner\"\npath = \"bootstrap.rs\"\n",
            environment.manifest
        );
        let environment_rs = format!(
            "{}\n{}",
            include_str!("environment.inc"),
            environment.deps_source
        );
        let bootstrap_rs = include_str!("bootstrap.inc");
        let lock = environment
            .lock
            .map(fs::read)
            .transpose()
            .map_err(|e| format!("Reading Cargo kernel lockfile: {e}"))?;
        let mut key = Sha256::new();
        for part in [
            env!("CARGO_PKG_VERSION").as_bytes(),
            manifest.as_bytes(),
            environment_rs.as_bytes(),
            bootstrap_rs.as_bytes(),
            lock.as_deref().unwrap_or_default(),
            toolchain.identity.as_bytes(),
        ] {
            key.update((part.len() as u64).to_le_bytes());
            key.update(part);
        }
        let key = format!("{:x}", key.finalize());
        let project = cache.join(format!("env-{}", &key[..20]));
        let built = Built::prepare(&project, &cancel, || {
            write_if_changed(&project.join("Cargo.toml"), manifest.as_bytes())?;
            write_if_changed(&project.join("environment.rs"), environment_rs.as_bytes())?;
            write_if_changed(&project.join("bootstrap.rs"), bootstrap_rs.as_bytes())?;
            if let Some(lock) = &lock {
                if !project.join("Cargo.lock").exists() {
                    write_if_changed(&project.join("Cargo.lock"), lock)?;
                }
            }
            build_environment(
                &project,
                &toolchain,
                environment.toolchain_cwd,
                &root,
                &cancel,
            )
        })?;
        let _ = fs::write(project.join(".last-used"), b"");
        prune_cache(cache, &project);
        let debug = project.join("target").join(&toolchain.target).join("debug");
        let deps = built.deps;
        let lib = debug.join(library_name("__wb_env"));
        if !lib.is_file() {
            return Err(format!(
                "Missing compiled Rust environment: {}",
                lib.display()
            ));
        }

        fs::create_dir(root.join("cells")).map_err(string)?;
        let binary = debug.join(format!("__wb_native_runner{}", env::consts::EXE_SUFFIX));
        let mut process = Command::new(binary);
        process
            .current_dir(notebook_cwd)
            .arg(&root)
            .stdin(Stdio::piped())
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
        let paths = [
            debug.as_path(),
            toolchain.libdir.as_path(),
            cell_dir.as_path(),
        ]
        .into_iter()
        .map(Path::to_path_buf)
        .chain(deps.iter().cloned())
        .chain(inherited.as_ref().into_iter().flat_map(env::split_paths));
        process.env(key, env::join_paths(paths).map_err(string)?);
        let mut child = process.spawn().map_err(string)?;
        let stdin = child.stdin.take();
        let run_limit = env::var("WORKBENCH_CELL_TIMEOUT")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|&secs| secs > 0)
            .map(Duration::from_secs);
        Ok(Self {
            root,
            toolchain_cwd: environment.toolchain_cwd.to_owned(),
            rustc_stamp: toolchain.stamp()?,
            rustc: toolchain.rustc,
            lib,
            deps,
            edition,
            target: toolchain.target,
            child,
            stdin,
            seq: 1,
            modules: 0,
            loaded: 0,
            declaration_revisions: 0,
            output_offsets: [0, 0],
            cancel,
            run_limit,
        })
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn compile_declarations(&mut self, source: &str) -> Result<PathBuf, String> {
        // Libraries already used by a cell remain loaded. Bound the number
        // of compiled revisions in the worker just as we bound cell modules.
        if self.declaration_revisions >= MAX_DECLARATION_REVISIONS {
            return Err("Native session reached its declaration revision limit. Reset the kernel to continue.".into());
        }
        let name = format!("__wb_defs_{}", self.declaration_revisions);
        let path = self.compile(&name, source, None)?;
        self.declaration_revisions += 1;
        Ok(path)
    }

    /// Compile a cell module. Returns the module name to pass to [`Self::run`].
    /// A failed compile leaves the worker and its values untouched.
    pub fn compile_cell(&mut self, source: &str, defs: Option<&Path>) -> Result<String, String> {
        if self.loaded >= MAX_LOADED_MODULES {
            return Err(format!("Native session reached its {MAX_LOADED_MODULES}-module limit. Restart it before compiling more cells."));
        }
        let name = format!("__wb_cell_{}", self.modules + 1);
        self.compile(&name, source, defs)?;
        self.modules += 1;
        Ok(name)
    }

    pub fn run(&mut self, module: &str) -> Result<RunOutput, String> {
        if !self.alive() {
            return Err(
                "The resident worker stopped. Reset it, then run the required earlier cells."
                    .into(),
            );
        }
        self.loaded += 1;
        self.request(&format!("run {module}"), self.run_limit)
    }

    fn compile(&self, name: &str, source: &str, defs: Option<&Path>) -> Result<PathBuf, String> {
        if Toolchain::stamp_of(&self.rustc)? != self.rustc_stamp {
            return Err(
                "Rust toolchain changed. Restart the native session before compiling another cell."
                    .into(),
            );
        }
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
        captured(compile, &self.root, COMPILE_LIMIT, Some(&self.cancel))?;
        Ok(module)
    }

    pub fn forget(&mut self, cells: &[usize]) -> Result<(), String> {
        if cells.is_empty() {
            return Ok(());
        }
        let list = cells.iter().map(usize::to_string).collect::<Vec<_>>();
        let outcome = self.request(&format!("forget {}", list.join(" ")), Some(FORGET_LIMIT))?;
        if outcome.status != 0 {
            return Err(format!(
                "Could not retire resident values: {}",
                outcome.stderr
            ));
        }
        Ok(())
    }

    fn request(&mut self, cmd: &str, limit: Option<Duration>) -> Result<RunOutput, String> {
        let sent = self
            .stdin
            .as_mut()
            .ok_or("The resident worker is closed.")
            .and_then(|stdin| {
                writeln!(stdin, "{} {cmd}", self.seq)
                    .and_then(|()| stdin.flush())
                    .map_err(|_| "The resident worker stopped accepting requests.")
            });
        if let Err(error) = sent {
            return Err(format!("{error} Reset it before continuing."));
        }
        let complete = format!("complete-{}", self.seq);
        self.wait_for(&complete, limit)?;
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

    fn wait_for(&mut self, file: &str, limit: Option<Duration>) -> Result<(), String> {
        let path = self.root.join(file);
        let now = Instant::now();
        loop {
            if path.is_file() {
                return Ok(());
            }
            let too_big = [0, 1].into_iter().any(|i| {
                fs::metadata(self.output_path(i))
                    .map(|m| m.len().saturating_sub(self.output_offsets[i]) > MAX_OUTPUT)
                    .unwrap_or(false)
            });
            let cancelled = self.cancel.load(Ordering::SeqCst);
            if too_big || cancelled || limit.is_some_and(|limit| now.elapsed() >= limit) {
                self.terminate();
                return Err(if cancelled {
                    INTERRUPTED.into()
                } else if too_big {
                    "Resident cell exceeded the output limit; worker reset required".into()
                } else {
                    "Resident cell exceeded WORKBENCH_CELL_TIMEOUT; worker reset required".into()
                });
            }
            if let Some(status) = self.child.try_wait().map_err(string)? {
                let stderr = self.read_output(1).unwrap_or_default();
                return Err(format!(
                    "Resident child exited ({status}); worker reset required\n{stderr}"
                ));
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn terminate(&mut self) {
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Closing stdin asks the child to exit; give it a moment to run
        // destructors of resident values before forcing termination.
        self.stdin = None;
        let started = Instant::now();
        while self.alive() && started.elapsed() < Duration::from_millis(750) {
            thread::sleep(Duration::from_millis(5));
        }
        self.terminate();
    }
}

/// The exact compiler used for a session. A rustup proxy is resolved to its
/// toolchain binary once, so every cell uses the toolchain the environment
/// was built with, and each compile skips the proxy.
struct Toolchain {
    rustc: PathBuf,
    identity: String,
    target: String,
    libdir: PathBuf,
}

impl Toolchain {
    fn resolve(cwd: &Path, scratch: &Path) -> Result<Self, String> {
        let configured = env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let probe = |program: &OsString, args: &[&str]| {
            let mut command = Command::new(program);
            command.current_dir(cwd).args(args);
            captured(command, scratch, PROBE_LIMIT, None)
        };
        let sysroot = PathBuf::from(probe(&configured, &["--print", "sysroot"])?.trim());
        let direct = sysroot
            .join("bin")
            .join(format!("rustc{}", env::consts::EXE_SUFFIX));
        let rustc = if direct.is_file() {
            direct.into_os_string()
        } else {
            configured
        };
        let identity = probe(&rustc, &["-vV"])?;
        let target = identity
            .lines()
            .find_map(|l| l.strip_prefix("host: "))
            .filter(|x| {
                !x.is_empty()
                    && x.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
            .ok_or("Could not identify the selected project's Rust host toolchain")?
            .to_owned();
        let libdir = PathBuf::from(
            probe(&rustc, &["--print", "target-libdir", "--target", &target])?.trim(),
        );
        Ok(Self {
            rustc: rustc.into(),
            identity,
            target,
            libdir,
        })
    }

    fn stamp(&self) -> Result<(Option<SystemTime>, u64), String> {
        Self::stamp_of(&self.rustc)
    }

    /// A cheap change detector for the compiler binary. A bare program name
    /// (no resolvable sysroot) cannot be checked and always matches.
    fn stamp_of(rustc: &Path) -> Result<(Option<SystemTime>, u64), String> {
        if rustc.components().count() <= 1 {
            return Ok((None, 0));
        }
        let meta = fs::metadata(rustc).map_err(|_| {
            "Rust toolchain changed. Restart the native session before compiling another cell."
        })?;
        Ok((meta.modified().ok(), meta.len()))
    }
}

/// A finished dependency environment. One process builds it under a lock
/// file; everyone else waits and then reuses it without invoking Cargo, so a
/// library in use is never relinked underneath a running session.
struct Built {
    deps: Vec<PathBuf>,
}

impl Built {
    const READY: &str = ".ready";

    fn prepare(
        project: &Path,
        cancel: &AtomicBool,
        build: impl FnOnce() -> Result<Vec<PathBuf>, String>,
    ) -> Result<Self, String> {
        let lock = project.with_extension("lock");
        let started = Instant::now();
        let mut build = Some(build);
        loop {
            if let Some(ready) = Self::ready(project) {
                return Ok(ready);
            }
            fs::create_dir_all(project)
                .map_err(|e| format!("Creating environment cache {}: {e}", project.display()))?;
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock)
            {
                Ok(mut file) => {
                    let _guard = RemoveOnDrop(lock.clone());
                    let _ = write!(file, "{}", std::process::id());
                    let _ = fs::remove_file(project.join(Self::READY));
                    let deps = (build.take().expect("built once"))()?;
                    let record = serde_json::to_string(&deps).map_err(string)?;
                    fs::write(project.join(Self::READY), record).map_err(string)?;
                    return Ok(Self { deps });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let owner = fs::read_to_string(&lock)
                        .ok()
                        .and_then(|s| s.trim().parse::<u32>().ok());
                    let age = fs::metadata(&lock)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok());
                    let abandoned = owner.is_some_and(|pid| !runner::process_exists(pid))
                        || age.is_some_and(|age| age > ENVIRONMENT_LIMIT);
                    if abandoned {
                        let _ = fs::remove_file(&lock);
                        continue;
                    }
                    if cancel.load(Ordering::SeqCst) {
                        return Err(INTERRUPTED.into());
                    }
                    if started.elapsed() > ENVIRONMENT_LIMIT {
                        return Err(format!(
                            "Timed out waiting for another session to build {}",
                            project.display()
                        ));
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(format!("Locking {}: {e}", lock.display())),
            }
        }
    }

    fn ready(project: &Path) -> Option<Self> {
        let text = fs::read_to_string(project.join(Self::READY)).ok()?;
        let deps: Vec<PathBuf> = serde_json::from_str(&text).ok()?;
        deps.iter().all(|d| d.is_dir()).then_some(Self { deps })
    }
}

struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Build `__wb_env` and the worker runner; returns dependency search paths.
///
/// Builds never touch the network. Crates already in Cargo's own download
/// cache are used as they are; only when Cargo reports that something is
/// missing do we run one `cargo fetch` for this target and build again. Each
/// crate is therefore downloaded at most once per machine, and a cached
/// environment needs no Cargo invocation at all. Cargo's own offline switch
/// (`CARGO_NET_OFFLINE=true` or `net.offline`) also disables that fetch.
fn build_environment(
    project: &Path,
    toolchain: &Toolchain,
    toolchain_cwd: &Path,
    scratch: &Path,
    cancel: &AtomicBool,
) -> Result<Vec<PathBuf>, String> {
    let cargo_target = project.join("target");
    let manifest = project.join("Cargo.toml");
    let cargo = |subcommand: &str| {
        let mut command = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        command
            .current_dir(toolchain_cwd)
            .env("CARGO_TARGET_DIR", &cargo_target)
            .env("RUSTC", &toolchain.rustc)
            .arg(subcommand)
            .arg("--manifest-path")
            .arg(&manifest)
            .args(["--target", &toolchain.target]);
        command
    };
    let build = || {
        let mut build = cargo("build");
        build
            .env_remove("RUSTC_WRAPPER")
            .env_remove("RUSTC_WORKSPACE_WRAPPER")
            .env_remove("RUSTFLAGS")
            .env(
                "CARGO_ENCODED_RUSTFLAGS",
                "-C\x1fprefer-dynamic\x1f-C\x1fpanic=unwind",
            )
            .args([
                "--offline",
                "--message-format=json",
                "--lib",
                "--bin",
                "__wb_native_runner",
            ]);
        build
    };
    let artifacts = match captured(build(), scratch, ENVIRONMENT_LIMIT, Some(cancel)) {
        Err(error) if needs_download(&error) => {
            captured(cargo("fetch"), scratch, ENVIRONMENT_LIMIT, Some(cancel)).map_err(
                |fetch| {
                    if fetch == INTERRUPTED {
                        fetch
                    } else {
                        format!(
                            "Some dependencies are not downloaded yet and fetching them failed. \
                         Connect to the network, or run `cargo fetch` for the kernel's \
                         Cargo.toml, then run the cell again.\n{fetch}"
                        )
                    }
                },
            )?;
            captured(build(), scratch, ENVIRONMENT_LIMIT, Some(cancel))?
        }
        other => other?,
    };
    let debug = cargo_target.join(&toolchain.target).join("debug");
    let mut deps = BTreeSet::from([debug.join("deps"), cargo_target.join("debug/deps")]);
    // Recent Cargo versions can put dependencies under per-unit build
    // directories instead of a shared deps directory. Consume its emitted
    // path manifest to find actual rlibs, rmeta and proc macro libraries.
    for artifact in artifacts
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|artifact| artifact["reason"] == "compiler-artifact")
    {
        for path in artifact["filenames"]
            .as_array()
            .into_iter()
            .flatten()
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
    let lib = debug.join(library_name("__wb_env"));
    let runner = debug.join(format!("__wb_native_runner{}", env::consts::EXE_SUFFIX));
    if !lib.is_file() || !runner.is_file() {
        return Err(format!(
            "Missing compiled Rust environment: {}",
            lib.display()
        ));
    }
    Ok(deps.into_iter().filter(|d| d.is_dir()).collect())
}

/// Whether an offline Cargo build failed only because crates or index
/// entries have not been downloaded. A false positive costs one `cargo fetch`.
fn needs_download(cargo_output: &str) -> bool {
    cargo_output.contains("--offline") || cargo_output.contains("offline mode")
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(path).is_ok_and(|current| current == bytes) {
        return Ok(());
    }
    // Several sessions (or processes) can prepare the same cache entry at
    // once; each writes a private temporary file and renames it into place.
    static TEMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_extension(format!("tmp-{}-{n}", std::process::id()));
    let written = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    match written {
        Ok(()) => Ok(()),
        Err(_) if fs::read(path).is_ok_and(|current| current == bytes) => Ok(()),
        Err(e) => Err(format!("Writing {}: {e}", path.display())),
    }
}

/// Remove environment builds that no session has used recently.
fn prune_cache(cache: &Path, keep: &Path) {
    let Ok(entries) = fs::read_dir(cache) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_environment = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with("env-"));
        let stale = fs::metadata(path.join(".last-used"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > CACHE_RETENTION);
        if is_environment && stale && path != keep {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn captured(
    command: Command,
    root: &Path,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<String, String> {
    let output = runner::capture_cancellable(command, root, timeout, cancel).map_err(string)?;
    if output.stop == Some(runner::INTERRUPTED) {
        return Err(INTERRUPTED.into());
    }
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
mod tests {
    use super::*;

    pub(crate) fn test_cache() -> PathBuf {
        env::var_os("WORKBENCH_CACHE_DIR").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/test-env-cache"),
            PathBuf::from,
        )
    }

    fn standalone(scratch: &Path) -> Worker {
        let cwd = env::current_dir().unwrap();
        Worker::new(
            scratch,
            &test_cache(),
            &Environment {
                manifest: "[package]\nname = \"wb-definition-probe\"\nversion = \"0.0.0\"\nedition = \"2021\"\nautobins = false",
                deps_source: "pub mod __deps {}",
                lock: None,
                toolchain_cwd: &cwd,
            },
            scratch,
            Arc::default(),
        )
        .unwrap()
    }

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

    fn run(worker: &mut Worker, statements: &str, defs: Option<&Path>) -> String {
        let module = worker.compile_cell(&code(statements), defs).unwrap();
        let out = worker.run(&module).unwrap();
        assert_eq!(out.status, 0, "{}", out.stderr);
        out.stdout.trim().to_owned()
    }

    #[test]
    fn revisions_share_identity_within_revision_without_restarting_worker() {
        let scratch = runner::Scratch::new().unwrap();
        let mut worker = standalone(&scratch.0);
        fs::write(scratch.0.join("input.txt"), "ABC").unwrap();

        let source = |tag: &str| {
            format!(
            "pub use std::path::PathBuf; pub struct Config(pub PathBuf); impl Config {{ pub fn describe(&self) -> String {{ format!(\"{{}}:{tag}\", self.0.display()) }} }}"
        )
        };
        let v1 = worker.compile("__wb_defs_a", &source("old"), None).unwrap();
        let first = run(
            &mut worker,
            r#"
            use __wb_defs::{Config, PathBuf};
            let mut file = std::fs::File::open("input.txt").unwrap();
            let mut bytes = [0];
            std::io::Read::read_exact(&mut file, &mut bytes).unwrap();
            println!("first:{}", bytes[0] as char);
            state.put(0, "file", file);
            state.put(0, "config", Config(PathBuf::from("data")));
        "#,
            Some(&v1),
        );
        assert_eq!(first, "first:A");

        let read_config = r#"println!("{}", state.take::<__wb_defs::Config>(0, "config").map(|c| { let text = c.describe(); state.put(0, "config", c); text }).unwrap());"#;
        assert_eq!(run(&mut worker, read_config, Some(&v1)), "data:old");

        assert!(worker
            .compile("__wb_defs_broken", "pub struct Config(pub Missing);", None)
            .is_err());
        assert_eq!(run(&mut worker, read_config, Some(&v1)), "data:old");

        let v2 = worker.compile("__wb_defs_b", &source("new"), None).unwrap();
        let after = run(
            &mut worker,
            r#"
            assert!(state.check::<__wb_defs::Config>(0, "config").is_err());
            let mut file = state.take::<std::fs::File>(0, "file").unwrap();
            let mut bytes = [0];
            std::io::Read::read_exact(&mut file, &mut bytes).unwrap();
            println!("after-edit:{}", bytes[0] as char);
            state.put(0, "file", file);
            state.put(0, "config", __wb_defs::Config(__wb_defs::PathBuf::from("data")));
        "#,
            Some(&v2),
        );
        assert_eq!(after, "after-edit:B");
        assert_eq!(run(&mut worker, read_config, Some(&v2)), "data:new");
    }

    #[test]
    fn sessions_share_one_cached_environment_and_idle_workers_exit_with_stdin() {
        let first = runner::Scratch::new().unwrap();
        let second = runner::Scratch::new().unwrap();
        let mut a = standalone(&first.0);
        let mut b = standalone(&second.0);
        // Both sessions link the same cached build, never a private copy.
        assert_eq!(a.lib, b.lib);
        assert!(a.lib.starts_with(test_cache()));
        run(&mut a, r#"state.put(0, "n", 1u8);"#, None);
        run(
            &mut b,
            r#"assert!(state.check::<u8>(0, "n").is_err());"#,
            None,
        );
        // Workers block on stdin rather than polling, and exit when it closes.
        a.stdin = None;
        let deadline = Instant::now() + Duration::from_secs(5);
        while a.alive() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!a.alive());
    }

    #[test]
    fn concurrent_sessions_build_an_environment_once() {
        let scratch = runner::Scratch::new().unwrap();
        let project = scratch.0.join("env-test");
        let builds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let threads: Vec<_> = (0..6)
            .map(|_| {
                let (project, builds) = (project.clone(), builds.clone());
                thread::spawn(move || {
                    Built::prepare(&project, &AtomicBool::new(false), || {
                        builds.fetch_add(1, Ordering::SeqCst);
                        thread::sleep(Duration::from_millis(300));
                        Ok(vec![project.clone()])
                    })
                    .map(|built| built.deps)
                })
            })
            .collect();
        for thread in threads {
            assert_eq!(thread.join().unwrap().unwrap(), vec![project.clone()]);
        }
        assert_eq!(builds.load(Ordering::SeqCst), 1);
        assert!(!project.with_extension("lock").exists());
    }

    #[test]
    fn a_failed_or_abandoned_build_is_retried() {
        let scratch = runner::Scratch::new().unwrap();
        let project = scratch.0.join("env-test");
        let failed = Built::prepare(&project, &AtomicBool::new(false), || Err("boom".into()));
        assert_eq!(failed.err().as_deref(), Some("boom"));
        // A lock left by a process that no longer exists is reclaimed.
        let mut exited = Command::new(if cfg!(windows) { "cmd" } else { "true" });
        if cfg!(windows) {
            exited.args(["/C", "exit"]);
        }
        let mut exited = exited.spawn().unwrap();
        let pid = exited.id();
        exited.wait().unwrap();
        fs::write(project.with_extension("lock"), pid.to_string()).unwrap();
        // Windows cannot check liveness; age the lock out instead.
        #[cfg(windows)]
        fs::File::options()
            .write(true)
            .open(project.with_extension("lock"))
            .unwrap()
            .set_modified(SystemTime::now() - ENVIRONMENT_LIMIT - Duration::from_secs(1))
            .unwrap();
        let built = Built::prepare(&project, &AtomicBool::new(false), || Ok(vec![]));
        assert!(built.is_ok());
    }

    #[test]
    fn only_missing_downloads_trigger_a_fetch() {
        let missing_index = "error: no matching package named `candle-metal-kernels` found\nlocation searched: crates.io index\nAs a reminder, you're using offline mode (--offline) which can sometimes cause surprising resolution failures";
        let missing_crate = "error: failed to download `serde v1.0.0`\nCaused by:\n  attempting to make an HTTP request, but --offline was specified";
        let missing_git = "error: failed to load source for dependency `x`\nCaused by:\n  can't checkout from 'https://example.invalid/x': you are in the offline mode (--offline)";
        assert!(needs_download(missing_index));
        assert!(needs_download(missing_crate));
        assert!(needs_download(missing_git));
        assert!(!needs_download(
            "error[E0308]: mismatched types\nerror: could not compile `x`"
        ));
    }

    #[test]
    fn cancelling_a_compile_keeps_the_worker() {
        let scratch = runner::Scratch::new().unwrap();
        let mut worker = standalone(&scratch.0);
        run(&mut worker, r#"state.put(0, "n", 7u32);"#, None);
        worker.cancel.store(true, Ordering::SeqCst);
        assert_eq!(
            worker.compile_cell(&code(""), None).unwrap_err(),
            INTERRUPTED
        );
        worker.cancel.store(false, Ordering::SeqCst);
        assert!(worker.alive());
        assert_eq!(
            run(
                &mut worker,
                r#"println!("{}", state.take::<u32>(0, "n").unwrap());"#,
                None
            ),
            "7"
        );
    }
}
