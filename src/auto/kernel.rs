use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) struct Kernel {
    edition: String,
    sections: String,
    cwd: PathBuf,
    lock: Option<PathBuf>,
}

impl Kernel {
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = fs::read(path).map_err(|err| err.to_string())?;
        let cfg: Value = serde_json::from_slice(&raw).map_err(|err| err.to_string())?;
        let field = |key: &str| {
            cfg[key]
                .as_str()
                .ok_or_else(|| format!("Kernel recipe missing {key}"))
        };
        let edition = field("edition")?;
        if !matches!(edition, "2018" | "2021" | "2024") {
            return Err("Unsupported Cargo edition".into());
        }
        let cwd = PathBuf::from(field("cwd")?);
        if !cwd.is_absolute() {
            return Err("The Cargo kernel path must be absolute.".into());
        }
        Ok(Self {
            edition: edition.to_owned(),
            sections: field("sections")?.to_owned(),
            cwd,
            lock: cfg["lock"].as_str().map(PathBuf::from),
        })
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
        let sections: toml::Value = self
            .sections
            .parse()
            .map_err(|e: toml::de::Error| e.to_string())?;
        let table = sections.as_table().ok_or("Bad Cargo kernel metadata")?;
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
