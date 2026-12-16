use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const MAX_OUTPUT: u64 = 1024 * 1024;
pub(crate) const COMPILER_LIMIT: Duration = Duration::from_secs(120);
pub(crate) const PROGRAM_LIMIT: Duration = Duration::from_secs(5);

pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new() -> io::Result<Self> {
        for _ in 0..64 {
            let counter = SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let path =
                std::env::temp_dir().join(format!("rnb-{}-{now}-{counter}", std::process::id()));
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
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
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

pub struct Run {
    pub compiler: Stage,
    pub program: Option<Stage>,
}

pub(crate) fn capture(mut command: Command, scratch: &Path, limit: Duration) -> io::Result<Stage> {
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
        if oversized || started.elapsed() >= limit {
            let _ = child.kill();
            let why = if oversized {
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

pub fn execute(path: &Path, prefix: &str) -> Result<Run, String> {
    let scratch = Scratch::new().map_err(|e| format!("Creating scratch directory: {e}"))?;
    let generated = scratch.0.join("input.rs");
    let binary = scratch
        .0
        .join(format!("notebook{}", std::env::consts::EXE_SUFFIX));
    fs::write(&generated, prefix).map_err(|e| format!("Writing generated program: {e}"))?;
    let mut rustc = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()));
    let cwd = path.parent().ok_or("Notebook needs a parent directory")?;
    let mut remap = generated.as_os_str().to_os_string();
    remap.push("=");
    remap.push(path);
    rustc
        .current_dir(cwd)
        .args([
            "--edition=2021",
            "--crate-name",
            "rnb_cell",
            "--remap-path-prefix",
        ])
        .arg(remap)
        .arg(&generated)
        .arg("-o")
        .arg(&binary);
    let compiler = capture(rustc, &scratch.0, COMPILER_LIMIT)
        .map_err(|e| format!("Could not compile with rustc: {e}"))?;
    let program = if compiler.success() {
        let mut command = Command::new(binary);
        command.current_dir(cwd);
        Some(
            capture(command, &scratch.0, PROGRAM_LIMIT)
                .map_err(|e| format!("Could not start compiled notebook: {e}"))?,
        )
    } else {
        None
    };
    Ok(Run { compiler, program })
}
