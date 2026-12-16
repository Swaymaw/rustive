//! Consent-gated installation and device authorization for trusted extensions.
use super::super::paths::{atomic, entropy, Result};
use crate::runner::Scratch;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const ARCHIVE_CAP: u64 = 300_000_000;
const BINARY_CAP: u64 = 600_000_000;
const LOG_CAP: u64 = 64 * 1024;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SetupSpec {
    pub install: Option<Install>,
    login: Login,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Install {
    version: String,
    artifacts: BTreeMap<String, Artifact>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    url: String,
    sha256: String,
    entry: String,
    bytes: u64,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Login {
    args: Vec<String>,
    url: String,
    code_prefix: String,
    #[serde(default)]
    code_prefix_alternates: Vec<String>,
    success_marker: String,
    #[serde(default)]
    success_alternates: Vec<String>,
    profile_env: String,
}
impl SetupSpec {
    pub fn validate(&self) -> Result<()> {
        let l = &self.login;
        if !valid_url(&l.url)
            || !env_key(&l.profile_env)
            || l.code_prefix.is_empty()
            || l.code_prefix.len() > 120
            || l.success_marker.is_empty()
            || l.success_marker.len() > 120
            || l.code_prefix_alternates.len() > 8
            || l.success_alternates.len() > 8
            || l.code_prefix_alternates
                .iter()
                .chain(&l.success_alternates)
                .any(|s| s.is_empty() || s.len() > 120)
            || l.args.is_empty()
            || l.args.len() > 24
            || l.args.iter().any(|s| s.len() > 240 || s.contains('\0'))
        {
            return Err("Invalid device sign-in settings in extension manifest.".into());
        }
        if let Some(i) = &self.install {
            if !component(&i.version)
                || i.artifacts.is_empty()
                || i.artifacts.len() > 12
                || i.artifacts.iter().any(|(target, a)| {
                    !component(target)
                        || !valid_url(&a.url)
                        || !component(&a.entry)
                        || !(1..=ARCHIVE_CAP).contains(&a.bytes)
                        || a.sha256.len() != 64
                        || !a.sha256.bytes().all(|b| b.is_ascii_hexdigit())
                })
            {
                return Err("Invalid pinned installer settings in extension manifest.".into());
            }
        }
        Ok(())
    }
}

fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
fn valid_url(url: &str) -> bool {
    url.len() <= 350
        && url.is_ascii()
        && !url
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        && !url.contains(['@', '\\', '#', '?', '%'])
        && url
            .strip_prefix("https://")
            .and_then(|s| s.split_once('/'))
            .is_some_and(|(host, path)| {
                !path.is_empty()
                    && host.split('.').count() >= 2
                    && host.split('.').all(|part| {
                        !part.is_empty()
                            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    })
            })
}
fn env_key(s: &str) -> bool {
    s.len() <= 64
        && (s.starts_with("WORKBENCH_") || s.ends_with("_HOME"))
        && !matches!(s, "HOME" | "CARGO_HOME" | "RUSTUP_HOME" | "XDG_CONFIG_HOME")
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}
fn target() -> String {
    let host = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    if cfg!(target_os = "linux") && cfg!(target_env = "musl") {
        format!("{host}-musl")
    } else {
        host
    }
}

#[derive(Default)]
struct Progress {
    running: bool,
    error: Option<String>,
    code: Option<String>,
    canceled: bool,
}
struct Job {
    task: &'static str,
    state: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

pub(super) struct Manager {
    root: PathBuf,
    jobs: BTreeMap<String, Job>,
}
impl Manager {
    pub fn new(state: &Path) -> Result<Self> {
        Ok(Self {
            root: state
                .canonicalize()
                .map_err(|e| e.to_string())?
                .join("providers"),
            jobs: BTreeMap::new(),
        })
    }
    fn profile(&self, id: &str) -> PathBuf {
        self.root.join(id).join("profile")
    }
    fn marker(&self, id: &str) -> PathBuf {
        self.profile(id).join(".workbench-connected")
    }
    pub fn connected(&self, id: &str) -> bool {
        fs::symlink_metadata(self.marker(id)).is_ok_and(|m| m.is_file() && !m.is_symlink())
    }
    pub fn executable(&self, id: &str, spec: &SetupSpec) -> Option<PathBuf> {
        let install = spec.install.as_ref()?;
        let asset = install.artifacts.get(&target())?;
        let binary = self.root.join(id).join(&install.version).join(&asset.entry);
        fs::symlink_metadata(&binary)
            .is_ok_and(|m| m.is_file() && !m.is_symlink())
            .then_some(binary)
    }
    pub fn patch_env(&self, cmd: &mut Command, id: &str, spec: &SetupSpec) {
        cmd.env(&spec.login.profile_env, self.profile(id));
        for key in ["DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
    }
    pub fn setup(
        &mut self,
        id: &str,
        spec: &SetupSpec,
        command: Option<PathBuf>,
        request: &Value,
    ) -> Result<Value> {
        let operation = request["operation"]
            .as_str()
            .ok_or("Choose a setup operation.")?;
        let asset = spec
            .install
            .as_ref()
            .and_then(|i| i.artifacts.get(&target()));
        if operation == "status" {
            return Ok(self.status(id, spec, command.is_some(), asset));
        }
        if operation == "cancel" {
            if let Some(job) = self.jobs.get(id) {
                job.cancel.store(true, Ordering::Release);
            }
            return Ok(self.status(id, spec, command.is_some(), asset));
        }
        if !matches!(operation, "install" | "login") {
            return Err("Unknown setup operation.".into());
        }
        if request["confirm"] != true {
            return Err("Confirm this setup action first.".into());
        }
        if self
            .jobs
            .get(id)
            .is_some_and(|job| job.state.lock().unwrap().running)
        {
            return Err("A setup action is already in progress.".into());
        }
        if self
            .jobs
            .values()
            .filter(|j| j.state.lock().unwrap().running)
            .count()
            >= 2
        {
            return Err("Wait for another extension setup to finish.".into());
        }
        let private = self.root.join(id);
        let mark = self.marker(id);
        let cancel = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(Progress {
            running: true,
            ..Progress::default()
        }));
        let signal = Arc::clone(&cancel);
        let report = Arc::clone(&state);
        let (kind, spawn): (&'static str, Box<dyn FnOnce() -> Result<()> + Send>) =
            if operation == "install" {
                if command.is_some() {
                    return Err("The provider executable is already installed.".into());
                }
                let artifact = asset
                    .cloned()
                    .ok_or("No managed installer is available for this platform.")?;
                let version = spec.install.as_ref().unwrap().version.clone();
                (
                    "installing",
                    Box::new(move || install(&private, &version, &artifact, &signal)),
                )
            } else {
                let program = command
                    .clone()
                    .ok_or("Install the provider before signing in.")?;
                let config = spec.login.clone();
                let profile = self.profile(id);
                (
                    "waiting",
                    Box::new(move || login(&program, &profile, &mark, &config, &signal, &report)),
                )
            };
        let report = Arc::clone(&state);
        let signal = Arc::clone(&cancel);
        let job = thread::Builder::new()
            .name("extension-setup".into())
            .spawn(move || {
                let result = spawn();
                let mut p = report.lock().unwrap();
                p.running = false;
                p.code = None;
                p.canceled = result.is_err() && signal.load(Ordering::Acquire);
                if !p.canceled {
                    p.error = result.err();
                }
            })
            .map_err(|e| e.to_string())?;
        if let Some(mut old) = self.jobs.insert(
            id.to_owned(),
            Job {
                task: kind,
                state,
                cancel,
                thread: Some(job),
            },
        ) {
            if let Some(handle) = old.thread.take() {
                let _ = handle.join();
            }
        }
        Ok(self.status(
            id,
            spec,
            command.is_some() || self.executable(id, spec).is_some(),
            asset,
        ))
    }
    fn status(
        &self,
        id: &str,
        spec: &SetupSpec,
        installed: bool,
        asset: Option<&Artifact>,
    ) -> Value {
        let phase = if installed && self.connected(id) {
            "ready"
        } else if installed {
            "needs_login"
        } else if asset.is_some() {
            "not_installed"
        } else {
            "unsupported"
        };
        let mut result = json!({
            "ok":true,"id":id,"phase":phase,"installed":installed,"login_url":spec.login.url,
            "install_source":asset.map(|a| &a.url),
            "download_bytes":asset.map(|a| a.bytes)
        });
        if let Some(job) = self.jobs.get(id) {
            let p = job.state.lock().unwrap();
            if p.running {
                result["phase"] = json!(job.task);
                if let Some(code) = &p.code {
                    result["code"] = json!(code);
                    result["url"] = json!(spec.login.url);
                }
            } else if let Some(err) = &p.error {
                result["phase"] = json!("failed");
                result["message"] = json!(err);
            } else if p.canceled {
                result["message"] = json!("Setup canceled.");
            }
        }
        result
    }
}
impl Drop for Manager {
    fn drop(&mut self) {
        for job in self.jobs.values() {
            job.cancel.store(true, Ordering::Release);
        }
        for job in self.jobs.values_mut() {
            if let Some(thread) = job.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

pub(super) fn process_env(cmd: &mut Command) {
    cmd.env_clear();
    for key in [
        "PATH",
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "TMPDIR",
        "TMP",
        "TEMP",
        "SYSTEMROOT",
    ] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
}

fn private_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        let mut dir = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            dir.mode(0o700);
        }
        match dir.create(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    if !fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !m.is_symlink()) {
        return Err("Expected a private provider directory, not a symbolic link.".into());
    }
    Ok(())
}

fn prep(path: &Path) -> Result<()> {
    let root = path.parent().ok_or("Missing provider state directory.")?;
    private_dir(root)?;
    private_dir(path)
}

fn check_cancel(signal: &AtomicBool) -> Result<()> {
    if signal.load(Ordering::Acquire) {
        Err("Setup canceled.".into())
    } else {
        Ok(())
    }
}

struct Limits<'a> {
    stdout: &'a Path,
    stdout_cap: u64,
    watched: Option<(&'a Path, u64)>,
    duration: Duration,
}
fn execute(
    mut command: Command,
    scratch: &Path,
    signal: &AtomicBool,
    limits: Limits<'_>,
    mut progress: impl FnMut(&str),
) -> Result<bool> {
    check_cancel(signal)?;
    let err = scratch.join("setup.stderr");
    command
        .stdin(Stdio::null())
        .stdout(File::create(limits.stdout).map_err(|e| e.to_string())?)
        .stderr(File::create(&err).map_err(|e| e.to_string())?);
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start the setup program: {e}"))?;
    let started = Instant::now();
    let mut last_lengths = (0, 0);
    loop {
        let exit = child.try_wait().map_err(|e| e.to_string());
        let size = |p| fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let lengths = (size(limits.stdout), size(&err));
        let too_large = lengths.0 > limits.stdout_cap
            || lengths.1 > LOG_CAP
            || limits.watched.is_some_and(|(p, cap)| size(p) > cap);
        let stop = if signal.load(Ordering::Acquire) {
            Some("Setup canceled.")
        } else if too_large {
            Some("The setup program exceeded its output limit.")
        } else if started.elapsed() > limits.duration {
            Some("The setup action timed out. Try again.")
        } else {
            None
        };
        if let Some(message) = stop {
            let _ = child.kill();
            let _ = child.wait();
            return Err(message.into());
        }
        if limits.stdout_cap == LOG_CAP && lengths != last_lengths {
            last_lengths = lengths;
            let read = |path| {
                let mut bytes = Vec::new();
                if let Ok(file) = File::open(path) {
                    let _ = file.take(LOG_CAP).read_to_end(&mut bytes);
                }
                String::from_utf8_lossy(&bytes).into_owned()
            };
            progress(&format!("{}\n{}", read(limits.stdout), read(&err)));
        }
        match exit {
            Ok(Some(status)) => return Ok(status.success()),
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        }
    }
}

fn install(private: &Path, version: &str, asset: &Artifact, signal: &AtomicBool) -> Result<()> {
    prep(private)?;
    let dest = private.join(version);
    private_dir(&dest)?;
    let scratch = Scratch::new().map_err(|e| e.to_string())?;
    let archive = scratch.0.join("release.archive");
    let out = scratch.0.join("setup.stdout");
    let mut curl = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    process_env(&mut curl);
    for key in [
        "https_proxy",
        "HTTPS_PROXY",
        "NO_PROXY",
        "no_proxy",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
        "CURL_CA_BUNDLE",
    ] {
        if let Some(value) = std::env::var_os(key) {
            curl.env(key, value);
        }
    }
    curl.current_dir(&scratch.0)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-redirs",
            "5",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "20",
            "--max-time",
            "300",
            "--max-filesize",
        ])
        .arg(asset.bytes.to_string())
        .arg("--output")
        .arg(&archive)
        .arg("--")
        .arg(&asset.url);
    if !execute(
        curl,
        &scratch.0,
        signal,
        Limits {
            stdout: &out,
            stdout_cap: LOG_CAP,
            watched: Some((&archive, asset.bytes)),
            duration: Duration::from_secs(310),
        },
        |_| {},
    )? {
        return Err(
            "The pinned provider download failed. Check your connection and try again.".into(),
        );
    }
    let mut file = File::open(&archive).map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() != asset.bytes {
        return Err("The downloaded archive has an unexpected size.".into());
    }
    let mut hash = Sha256::new();
    let mut data = vec![0; 256 * 1024];
    loop {
        check_cancel(signal)?;
        let count = file.read(&mut data).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&data[..count]);
    }
    if !format!("{:x}", hash.finalize()).eq_ignore_ascii_case(&asset.sha256) {
        return Err(
            "The downloaded archive failed its SHA-256 check. Nothing was installed.".into(),
        );
    }
    let staged = dest.join(format!(".install-{}", entropy()?));
    let result = (|| {
        let mut tar = Command::new(if cfg!(windows) { "tar.exe" } else { "tar" });
        process_env(&mut tar);
        // Never give the archive permission to create paths. A single named
        // member is streamed into our new regular file with no archive modes.
        tar.current_dir(&scratch.0)
            .arg("-xOf")
            .arg(&archive)
            .arg("--")
            .arg(&asset.entry);
        if !execute(
            tar,
            &scratch.0,
            signal,
            Limits {
                stdout: &staged,
                stdout_cap: BINARY_CAP,
                watched: None,
                duration: Duration::from_secs(180),
            },
            |_| {},
        )? {
            return Err("Could not extract the pinned provider executable.".into());
        }
        let mut magic = [0u8; 4];
        File::open(&staged)
            .and_then(|mut f| f.read_exact(&mut magic))
            .map_err(|e| e.to_string())?;
        let valid = if cfg!(windows) {
            &magic[..2] == b"MZ"
        } else if cfg!(target_os = "macos") {
            matches!(
                magic,
                [0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe] | [0xca, 0xfe, 0xba, 0xbf]
            )
        } else {
            magic == *b"\x7fELF"
        };
        if !valid {
            return Err(
                "The extracted archive member is not a native executable for this OS.".into(),
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
        File::options()
            .write(true)
            .open(&staged)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        check_cancel(signal)?;
        fs::rename(&staged, dest.join(&asset.entry)).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_file(staged);
    result
}

fn without_csi(s: &str) -> String {
    let mut chars = s.chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for ch in chars.by_ref() {
                if ('@'..='~').contains(&ch) {
                    break;
                }
            }
        } else if !c.is_control() || c == '\n' || c == '\t' {
            out.push(c);
        }
    }
    out
}

fn device_code(text: &str, prefix: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (_, code) = line.split_once(prefix)?;
        let code = code
            .split_whitespace()
            .next()?
            .trim_matches(['`', '"', '\'', '.']);
        let bytes = code.as_bytes();
        (bytes.len() == 9
            && bytes[4] == b'-'
            && bytes
                .iter()
                .enumerate()
                .all(|(i, b)| i == 4 || b.is_ascii_digit() || b.is_ascii_uppercase()))
        .then(|| code.to_owned())
    })
}

fn login(
    executable: &Path,
    profile: &Path,
    marker: &Path,
    config: &Login,
    signal: &AtomicBool,
    report: &Mutex<Progress>,
) -> Result<()> {
    let private = profile.parent().ok_or("Missing provider directory.")?;
    prep(private)?;
    private_dir(profile)?;
    let scratch = Scratch::new().map_err(|e| e.to_string())?;
    let out = scratch.0.join("login.stdout");
    let mut command = Command::new(executable);
    process_env(&mut command);
    for key in ["DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command
        .current_dir(&scratch.0)
        .env(&config.profile_env, profile)
        .args(&config.args);
    let mut saw_success = false;
    let completed = execute(
        command,
        &scratch.0,
        signal,
        Limits {
            stdout: &out,
            stdout_cap: LOG_CAP,
            watched: None,
            duration: Duration::from_secs(900),
        },
        |text| {
            let text = without_csi(text);
            if let Some(code) = std::iter::once(&config.code_prefix)
                .chain(&config.code_prefix_alternates)
                .find_map(|prefix| device_code(&text, prefix))
            {
                report.lock().unwrap().code = Some(code);
            }
            saw_success = text
                .lines()
                .any(|line| line.trim_start().starts_with(&config.success_marker));
        },
    )?;
    if !completed || !saw_success {
        // Never return authentication stdout/stderr to the browser.
        return Err(
            "Provider sign-in did not complete. Check the host's keychain and retry.".into(),
        );
    }
    check_cancel(signal)?;
    let mut new_marker = Vec::new();
    new_marker
        .write_all(b"connected\n")
        .map_err(|e| e.to_string())?;
    atomic(marker, &new_marker, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_safe_device_codes_and_https_links_pass() {
        let text = without_csi(
            "hello\n\u{1b}[32mEnter one-time code: AB12-CD34\u{1b}[0m at https://somewhere.invalid",
        );
        assert_eq!(
            device_code(&text, "Enter one-time code:"),
            Some("AB12-CD34".into())
        );
        assert!(device_code(
            "Enter one-time code: abc-secret-token",
            "Enter one-time code:"
        )
        .is_none());
        assert!(valid_url("https://github.com/login/device"));
        for nope in [
            "http://github.com/login/device",
            "https://evil.test@github.com/device",
            "https://github.com\\evil.test/device",
            "https://github.com/device?secret=token",
        ] {
            assert!(!valid_url(nope));
        }
    }
}
