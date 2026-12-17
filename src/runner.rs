use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, Instant},
};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);
const MAX_OUTPUT: u64 = 1024 * 1024;
const PREFIX: &str = "rnb-";

/// A private temporary directory, removed on drop. Its name records the
/// owning process so a later run can remove directories left by a crash.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new() -> io::Result<Self> {
        for _ in 0..64 {
            let counter = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("{PREFIX}{}-{now}-{counter}", std::process::id()));
            let mut dir = fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                dir.mode(0o700);
            }
            match dir.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate scratch directory",
        ))
    }

    /// Remove scratch directories whose owning process no longer exists.
    /// Directories are kept whenever ownership is uncertain.
    pub(crate) fn sweep_stale() -> usize {
        let Ok(entries) = fs::read_dir(std::env::temp_dir()) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(pid) = name.to_str().and_then(owner) else {
                continue;
            };
            let is_dir = entry
                .file_type()
                .is_ok_and(|t| t.is_dir() && !t.is_symlink());
            if is_dir && pid != std::process::id() && !process_exists(pid) {
                removed += usize::from(fs::remove_dir_all(entry.path()).is_ok());
            }
        }
        removed
    }
}

/// The owning PID of a name created by [`Scratch::new`]: `rnb-PID-NANOS-N`.
fn owner(name: &str) -> Option<u32> {
    let mut parts = name.strip_prefix(PREFIX)?.split('-');
    let pid = parts.next()?.parse().ok()?;
    let rest: Vec<_> = parts.collect();
    (rest.len() == 2
        && rest
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
    .then_some(pid)
}

#[cfg(unix)]
pub(crate) fn process_exists(pid: u32) -> bool {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    let Ok(pid) = i32::try_from(pid) else {
        return true;
    };
    // Signal 0 performs only the existence and permission checks.
    if unsafe { kill(pid, 0) } == 0 {
        return true;
    }
    // ESRCH is 3 on every supported Unix: no such process.
    io::Error::last_os_error().raw_os_error() != Some(3)
}

#[cfg(not(unix))]
pub(crate) fn process_exists(_: u32) -> bool {
    // Without a portable liveness check, never delete another process's files.
    true
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Persistent cache for compiled dependency environments, shared by every
/// session and kept across restarts. `WORKBENCH_CACHE_DIR` overrides it.
pub(crate) fn cache_root() -> PathBuf {
    let var = |key: &str| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = var("WORKBENCH_CACHE_DIR") {
        return dir;
    }
    let platform = if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Caches"))
    } else if cfg!(windows) {
        var("LOCALAPPDATA")
    } else {
        var("XDG_CACHE_HOME").or_else(|| var("HOME").map(|h| h.join(".cache")))
    };
    platform
        .unwrap_or_else(std::env::temp_dir)
        .join("workbench-lab")
}

pub struct Stage {
    pub status: ExitStatus,
    pub stop: Option<&'static str>,
    pub stdout: String,
    pub stderr: String,
}

impl Stage {
    pub fn success(&self) -> bool {
        self.status.success() && self.stop.is_none()
    }
}

pub(crate) const INTERRUPTED: &str = "interrupted";

pub(crate) fn capture(command: Command, scratch: &Path, limit: Duration) -> io::Result<Stage> {
    capture_cancellable(command, scratch, limit, None)
}

/// Run `command` with bounded output. The child is killed when it exceeds
/// the output limit, the time limit, or when `cancel` becomes true.
pub(crate) fn capture_cancellable(
    mut command: Command,
    scratch: &Path,
    limit: Duration,
    cancel: Option<&AtomicBool>,
) -> io::Result<Stage> {
    let out = scratch.join("stdout");
    let err = scratch.join("stderr");
    command
        .stdin(Stdio::null())
        .stdout(File::create(&out)?)
        .stderr(File::create(&err)?);
    let mut child = command.spawn()?;
    let started = Instant::now();
    let (status, stop) = loop {
        if let Some(status) = child.try_wait()? {
            break (status, None);
        }
        let oversized =
            fs::metadata(&out)?.len() > MAX_OUTPUT || fs::metadata(&err)?.len() > MAX_OUTPUT;
        let cancelled = cancel.is_some_and(|c| c.load(Ordering::SeqCst));
        if oversized || cancelled || started.elapsed() >= limit {
            let _ = child.kill();
            let why = if cancelled {
                INTERRUPTED
            } else if oversized {
                "output limit exceeded"
            } else {
                "timed out"
            };
            break (child.wait()?, Some(why));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    fn read(path: &Path) -> io::Result<String> {
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_OUTPUT + 1)
            .read_to_end(&mut bytes)?;
        let clipped = bytes.len() as u64 > MAX_OUTPUT;
        bytes.truncate(MAX_OUTPUT as usize);
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if clipped {
            text.push_str("\n[rnb: output truncated]\n");
        }
        Ok(text)
    }
    Ok(Stage {
        status,
        stop,
        stdout: read(&out)?,
        stderr: read(&err)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_names_identify_their_owner() {
        let scratch = Scratch::new().unwrap();
        let name = scratch.0.file_name().unwrap().to_str().unwrap();
        assert_eq!(owner(name), Some(std::process::id()));
        for other in [
            "rnb-auto-1-2",
            "rnb-lab-x",
            "rnb-12-34",
            "rnb-1-2-3-4",
            "rnb-1-a-3",
        ] {
            assert_eq!(owner(other), None, "{other}");
        }
    }

    #[test]
    fn sweeping_keeps_live_scratch_directories() {
        let scratch = Scratch::new().unwrap();
        Scratch::sweep_stale();
        assert!(scratch.0.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn sweeping_removes_directories_of_exited_processes() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        let dir = std::env::temp_dir().join(format!("{PREFIX}{pid}-1-0"));
        fs::create_dir_all(&dir).unwrap();
        Scratch::sweep_stale();
        assert!(!dir.exists() || process_exists(pid));
    }
}
