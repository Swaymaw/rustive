use super::paths::{hash, hidden, read_text, Kernel, Result, MAX_SOURCE};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

fn q(s: &str) -> String {
    json!(s).to_string()
}
fn arr(v: &Value) -> String {
    v.as_array()
        .map(|a| json!(a).to_string())
        .unwrap_or("[]".into())
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .ok_or_else(|| format!("Cargo metadata missing {k}"))
}
fn values(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn read_stamp(file: &Path, stamp: &mut String) -> Result<()> {
    let meta = fs::metadata(file).map_err(|e| e.to_string())?;
    stamp.push_str(&format!(
        "{}:{:?}:{}\n",
        file.display(),
        meta.modified().ok(),
        meta.len()
    ));
    if matches!(
        file.file_name().and_then(|x| x.to_str()),
        Some(
            "Cargo.toml" | "Cargo.lock" | "rust-toolchain" | "rust-toolchain.toml" | "config.toml"
        )
    ) {
        stamp.push_str(&read_text(file, MAX_SOURCE)?);
    }
    Ok(())
}
fn walk(
    p: &Path,
    root: &Path,
    skip: &Path,
    seen: &mut BTreeSet<PathBuf>,
    stamp: &mut String,
    depth: usize,
    budget: &mut usize,
) -> Result<()> {
    if depth > 24 {
        return Ok(());
    }
    let mut paths = fs::read_dir(p)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect::<Vec<_>>();
    paths.sort();
    for item in paths {
        *budget = budget
            .checked_sub(1)
            .ok_or("Kernel source scan is too large")?;
        let n = item.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if hidden(n) || item == skip || fs::symlink_metadata(&item).is_ok_and(|m| m.is_symlink()) {
            continue;
        }
        if item.is_dir() {
            walk(&item, root, skip, seen, stamp, depth + 1, budget)?;
        } else if (matches!(
            n,
            "Cargo.toml" | "Cargo.lock" | "rust-toolchain" | "rust-toolchain.toml" | "build.rs"
        ) || (n.ends_with(".rs")
            && item
                .strip_prefix(root)
                .is_ok_and(|r| r.components().any(|c| c.as_os_str() == "src"))))
            && seen.insert(item.clone())
        {
            read_stamp(&item, stamp)?;
        }
    }
    Ok(())
}

pub struct Recipes {
    cache: BTreeMap<String, (String, Value)>,
}
impl Recipes {
    pub fn new() -> Self {
        Self {
            cache: BTreeMap::new(),
        }
    }
    pub fn recipe(&mut self, k: &Kernel, notebook: &Path, temp: &Path) -> Result<(String, Value)> {
        let manifest = k.manifest.canonicalize().map_err(|e| e.to_string())?;
        if manifest != k.manifest {
            return Err("Manifest path changed. Register it again.".into());
        }
        let cwd = manifest.parent().ok_or("No Cargo package folder")?;
        let mut snapshot = String::new();
        for dir in cwd.ancestors().take(20) {
            for f in [
                "Cargo.toml",
                "Cargo.lock",
                "rust-toolchain",
                "rust-toolchain.toml",
                ".cargo/config.toml",
                ".cargo/config",
            ] {
                let path = dir.join(f);
                if path.is_file() {
                    read_stamp(&path, &mut snapshot)?;
                }
            }
        }
        let key = hash(&snapshot);
        if !self
            .cache
            .get(&k.id)
            .is_some_and(|(saved, _)| *saved == key)
        {
            let log = crate::runner::Scratch::new().map_err(|e| e.to_string())?;
            let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
            cmd.current_dir(cwd)
                .args([
                    "metadata",
                    "--offline",
                    "--no-deps",
                    "--format-version",
                    "1",
                    "--manifest-path",
                ])
                .arg(&manifest);
            let ready = crate::runner::capture(cmd, &log.0, Duration::from_secs(45))
                .map_err(|e| e.to_string())?;
            if !ready.success() {
                return Err(format!(
                    "Cargo could not read the kernel:\n{}",
                    ready.stderr
                ));
            }
            let metadata = serde_json::from_str::<Value>(&ready.stdout)
                .map_err(|e| format!("Cargo metadata: {e}"))?;
            self.cache.insert(k.id.clone(), (key, metadata));
        }
        let info = &self.cache[&k.id].1;
        let pkg = values(&info["packages"])
            .find(|pkg| {
                pkg["manifest_path"]
                    .as_str()
                    .is_some_and(|f| Path::new(f) == manifest)
            })
            .ok_or("Select a package Cargo.toml")?;
        let workspace = PathBuf::from(text(info, "workspace_root")?);
        let top = workspace.join("Cargo.toml");
        if top.is_file() {
            let doc = read_text(&top, MAX_SOURCE)?
                .parse::<toml::Value>()
                .map_err(|e| e.to_string())?;
            if doc.get("patch").is_some() || doc.get("replace").is_some() {
                return Err(
                    "Workspace [patch] and [replace] aren't supported by projected kernels.".into(),
                );
            }
        }
        let lib = values(&pkg["targets"]).find(|t| {
            values(&t["kind"])
                .any(|k| matches!(k.as_str(), Some("lib" | "rlib" | "dylib" | "proc-macro")))
        });
        let deps = values(&pkg["dependencies"]).filter(|d| d["kind"].is_null());
        let mut inputs = BTreeSet::from([cwd.to_owned()]);
        for candidate in values(&info["packages"]) {
            if let Some(dir) = candidate["manifest_path"]
                .as_str()
                .and_then(|m| Path::new(m).parent())
            {
                inputs.insert(dir.to_owned());
            }
        }
        let mut rows: BTreeMap<Option<&str>, Vec<String>> = BTreeMap::new();
        let mut names = BTreeSet::new();
        for d in deps {
            let original = text(d, "name")?;
            let alias = d["rename"].as_str().unwrap_or(original);
            names.insert(alias.replace('-', "_"));
            let req = text(d, "req")?;
            let mut args = vec![];
            if alias != original {
                args.push(format!("package = {}", q(original)));
            }
            if let Some(path) = d["path"].as_str() {
                inputs.insert(PathBuf::from(path));
                args.push(format!("path = {}", q(path)));
                if req != "*" {
                    args.push(format!("version = {}", q(req)));
                }
            } else {
                if d["registry"].is_string()
                    || d["source"].as_str().is_some_and(|s| {
                        !matches!(
                            s,
                            "registry+https://github.com/rust-lang/crates.io-index"
                                | "sparse+https://index.crates.io/"
                        )
                    })
                {
                    return Err(format!("Git and alternate-registry dependency {alias:?} cannot be projected faithfully."));
                }
                args.push(format!("version = {}", q(req)));
            }
            if d["optional"] == true {
                args.push("optional = true".into());
            }
            if d["uses_default_features"] == false {
                args.push("default-features = false".into());
            }
            if values(&d["features"]).count() > 0 {
                args.push(format!("features = {}", arr(&d["features"])));
            }
            rows.entry(d["target"].as_str()).or_default().push(format!(
                "{} = {{{}}}",
                q(alias),
                args.join(", ")
            ));
        }
        if names.contains("__rnb_transport") {
            return Err("Reserved crate name __rnb_transport.".into());
        }
        if let Some(lib) = lib {
            let name = text(lib, "name")?;
            if names.contains(&name.replace('-', "_")) {
                return Err("Kernel library name conflicts with a dependency.".into());
            }
            rows.entry(None).or_default().push(format!(
                "{} = {{package = {}, path = {}}}",
                q(name),
                q(text(pkg, "name")?),
                q(&cwd.to_string_lossy())
            ));
        }
        rows.entry(None)
            .or_default()
            .push("\"__rnb_transport\" = {path = \"__rnb_transport\"}".into());
        let mut sections = String::new();
        for (target, mut entries) in rows {
            entries.sort();
            sections.push_str(&target.map_or_else(
                || "[dependencies]\n".into(),
                |target| format!("[target.{}.dependencies]\n", q(target)),
            ));
            sections.push_str(&entries.join("\n"));
            sections.push('\n');
        }
        if let Some(f) = pkg["features"].as_object().filter(|f| !f.is_empty()) {
            sections.push_str("[features]\n");
            for (k, v) in f {
                sections.push_str(&format!("{} = {}\n", q(k), arr(v)));
            }
        }
        let mut seen = BTreeSet::new();
        let mut budget = 35000;
        for dir in inputs {
            if dir.is_dir() {
                walk(
                    &dir,
                    &dir,
                    notebook,
                    &mut seen,
                    &mut snapshot,
                    0,
                    &mut budget,
                )?;
            }
        }
        snapshot.push_str(&sections);
        let target = temp.join("targets").join(&k.id);
        let lock = workspace.join("Cargo.lock");
        Ok((
            hash(&snapshot),
            json!({"edition":text(pkg,"edition")?,"sections":sections,"cwd":cwd,"target":target,"lock":if lock.is_file(){Some(lock)}else{None}}),
        ))
    }
}
