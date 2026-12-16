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

pub(super) struct NativeProject {
    pub manifest: String,
    pub deps_source: String,
    pub cwd: PathBuf,
    pub lock: Option<PathBuf>,
}

impl NativeProject {
    pub fn standalone(cwd: &Path) -> Self {
        Self {
            manifest: "[package]\nname = \"__wb_native\"\nversion = \"0.0.0\"\nedition = \"2021\"\nautobins = false\n".into(),
            deps_source: "pub mod __deps {}\n".into(),
            cwd: cwd.to_path_buf(),
            lock: None,
        }
    }
}

impl Kernel {
    pub(super) fn native_project(&self) -> Result<NativeProject, String> {
        let mut sections: toml::Value = self
            .sections
            .parse()
            .map_err(|e: toml::de::Error| e.to_string())?;
        let table = sections.as_table_mut().ok_or("Bad Cargo kernel metadata")?;
        if let Some(deps) = table
            .get_mut("dependencies")
            .and_then(toml::Value::as_table_mut)
        {
            deps.remove("__rnb_transport");
        }
        let mut default_deps = std::collections::BTreeSet::new();
        if let Some(features) = table.get("features").and_then(toml::Value::as_table) {
            let mut queue = vec!["default"];
            let mut checked = std::collections::BTreeSet::new();
            while let Some(name) = queue.pop() {
                if !checked.insert(name) {
                    continue;
                }
                for edge in features
                    .get(name)
                    .and_then(toml::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(toml::Value::as_str)
                {
                    if let Some(dep) = edge.strip_prefix("dep:") {
                        default_deps.insert(dep);
                    } else if let Some((dep, _)) = edge.split_once('/') {
                        if !dep.ends_with('?') {
                            default_deps.insert(dep);
                        }
                    } else {
                        if !features.contains_key(edge) {
                            default_deps.insert(edge);
                        }
                        queue.push(edge);
                    }
                }
            }
        }
        let aliases = |deps: Option<&toml::Value>| -> Result<Vec<String>, String> {
            deps.and_then(toml::Value::as_table)
                .into_iter()
                .flatten()
                .filter(|(name, config)| {
                    config.get("optional").and_then(toml::Value::as_bool) != Some(true)
                        || default_deps.contains(name.as_str())
                })
                .map(|(name, _)| {
                    let id = name.replace('-', "_");
                    let token = format!("r#{id}");
                    if syn::parse_str::<syn::Ident>(&token).is_err() || id.starts_with("__wb_") {
                        return Err(format!("Unsupported native dependency name {name:?}"));
                    }
                    Ok(token)
                })
                .collect()
        };
        let active = aliases(table.get("dependencies"))?;
        let mut deps_source = active
            .iter()
            .map(|name| format!("pub extern crate {name};\n"))
            .collect::<String>();
        if let Some(targets) = table.get("target").and_then(toml::Value::as_table) {
            let mut groups = std::collections::BTreeMap::<String, Vec<String>>::new();
            for (condition, row) in targets {
                let cfg = condition
                    .strip_prefix("cfg(")
                    .and_then(|s| s.strip_suffix(')'));
                let names = aliases(row.get("dependencies"))?;
                for alias in names.into_iter().filter(|a| !active.contains(a)) {
                    let cfg = cfg.ok_or_else(||format!("Named target {condition:?} is not yet supported in native session dependencies"))?;
                    syn::parse_str::<syn::Meta>(cfg).map_err(|_| "Invalid Cargo target cfg")?;
                    groups.entry(alias).or_default().push(cfg.to_owned());
                }
            }
            for (alias, cfg) in groups {
                deps_source.push_str(&format!(
                    "#[cfg(any({}))]\npub extern crate {alias};\n",
                    cfg.join(", ")
                ));
            }
        }
        let deps_source = format!("pub mod __deps {{\n{deps_source}}}\n");
        Ok(NativeProject {
            manifest: format!("[package]\nname = \"__wb_native\"\nversion = \"0.0.0\"\nedition = {:?}\nautobins = false\n\n{}",self.edition,toml::to_string(&sections).map_err(|e| e.to_string())?),
            deps_source,
            cwd: self.cwd.clone(),
            lock: self.lock.clone(),
        })
    }
}
