use crate::runner;
use serde_json::Value;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const TRANSPORT: &str = r#"
[package]
name = "__rnb_transport"
version = "0.0.0"
edition = "2021"

[dependencies]
serde = "1"
serde_json = { version = "1.0.157", features = ["float_roundtrip"] }
"#;

pub struct Kernel {
    edition: String,
    sections: String,
    cwd: PathBuf,
    target: PathBuf,
    lock: Option<PathBuf>,
    binary: String,
}

impl Kernel {
    pub fn load(path: &Path, scratch: &Path) -> Result<Self, String> {
        let cfg: Value = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let get = |key: &str| {
            cfg[key]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("Kernel recipe missing {key}"))
        };
        let edition = get("edition")?;
        if !matches!(edition.as_str(), "2018" | "2021" | "2024") {
            return Err("Unsupported Cargo edition".into());
        }
        let cwd = PathBuf::from(get("cwd")?);
        let target = PathBuf::from(get("target")?);
        if !cwd.is_absolute() || !target.is_absolute() {
            return Err("Kernel paths must be absolute".into());
        }
        let binary = scratch
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("No session binary name")?
            .to_owned();
        Ok(Self {
            edition,
            sections: get("sections")?,
            cwd,
            target,
            lock: cfg["lock"].as_str().map(PathBuf::from),
            binary,
        })
    }

    pub fn initialize(&self, root: &Path) -> Result<(), String> {
        let transport = root.join("__rnb_transport");
        fs::create_dir_all(transport.join("src"))
            .and_then(|_| fs::write(transport.join("Cargo.toml"), TRANSPORT))
            .and_then(|_| {
                fs::write(
                    transport.join("src/lib.rs"),
                    "pub use serde; pub use serde_json;\n",
                )
            })
            .map_err(|e| e.to_string())?;
        let manifest = format!(
            r#"[package]
name = "{bin}"
version = "0.0.0"
edition = "{edition}"
autobins = false

[[bin]]
name = "{bin}"
path = "src/main.rs"

{sections}"#,
            bin = self.binary,
            edition = self.edition,
            sections = self.sections
        );
        fs::write(root.join("Cargo.toml"), manifest).map_err(|e| e.to_string())?;
        if let Some(lock) = &self.lock {
            fs::copy(lock, root.join("Cargo.lock"))
                .map_err(|e| format!("Seeding kernel lockfile: {e}"))?;
        }
        Ok(())
    }

    pub fn compile(&self, root: &Path) -> Result<runner::Stage, String> {
        let displayed = "generated-cell-wrapper.rs";
        let mut relative = OsString::from("src/main.rs=");
        relative.push(displayed);
        let mut absolute = root.join("src/main.rs").into_os_string();
        absolute.push("=");
        absolute.push(displayed);
        let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        cargo
            .current_dir(&self.cwd)
            .env("CARGO_TARGET_DIR", &self.target)
            .args([
                "rustc",
                "--offline",
                "--quiet",
                "--color",
                "never",
                "--message-format=json",
                "--manifest-path",
            ])
            .arg(root.join("Cargo.toml"))
            .args(["--bin", &self.binary, "--", "--remap-path-prefix"])
            .arg(relative)
            .arg("--remap-path-prefix")
            .arg(absolute);
        runner::capture(cargo, root, Duration::from_secs(180))
            .map_err(|e| format!("Starting Cargo kernel: {e}"))
    }

    pub fn binary(&self) -> PathBuf {
        self.target
            .join("debug")
            .join(format!("{}{}", self.binary, std::env::consts::EXE_SUFFIX))
    }

    pub fn clean_outputs(&self) {
        // Keep shared compilation artifacts for the registry, but don't leave
        // runnable per-document binaries after the notebook session closes.
        let _ = fs::remove_file(self.binary());
    }
}
