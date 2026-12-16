use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::hash_map::DefaultHasher,
    fs::{self, OpenOptions},
    hash::{Hash, Hasher},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub const MAX_SOURCE: usize = 1024 * 1024;
pub type Result<T> = std::result::Result<T, String>;

pub fn hash<T: Hash + ?Sized>(value: &T) -> String {
    let mut h = DefaultHasher::new();
    value.hash(&mut h);
    format!("{:016x}", h.finish())
}

pub fn entropy() -> Result<String> {
    let mut bytes = [0u8; 24];
    getrandom::getrandom(&mut bytes).map_err(|e| format!("Local randomness unavailable: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
pub fn read(path: &Path, max: usize) -> Result<Vec<u8>> {
    let mut file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Only regular files can be opened.".into());
    }
    let mut out = Vec::new();
    (&mut file)
        .take(max as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| e.to_string())?;
    if out.len() > max {
        return Err("File is too large for Lab.".into());
    }
    Ok(out)
}
pub fn read_text(path: &Path, max: usize) -> Result<String> {
    String::from_utf8(read(path, max)?).map_err(|_| "This is not a UTF-8 text file.".into())
}
pub fn atomic(path: &Path, bytes: &[u8], before: Option<&[u8]>) -> Result<()> {
    let parent = path.parent().ok_or("File has no parent directory")?;
    let tmp = parent.join(format!(".rnb-{}.tmp", entropy()?));
    let result = (|| -> Result<()> {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp).map_err(|e| e.to_string())?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        drop(file);
        if let Some(prev) = before {
            if fs::symlink_metadata(path)
                .map_err(|e| e.to_string())?
                .file_type()
                .is_symlink()
                || read(path, MAX_SOURCE)? != prev
            {
                return Err("Source changed while saving. Reload it first.".into());
            }
            let perm = fs::metadata(path).map_err(|e| e.to_string())?.permissions();
            fs::set_permissions(&tmp, perm).map_err(|e| e.to_string())?;
        }
        fs::rename(&tmp, path).map_err(|e| format!("Saving {}: {e}", path.display()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn hidden(s: &str) -> bool {
    s.starts_with('.')
        || matches!(
            s,
            "target" | "node_modules" | "__pycache__" | "vendor" | "venv"
        )
}
pub fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
pub fn abs(s: &str) -> Result<PathBuf> {
    let p = Path::new(s);
    if !p.is_absolute() {
        return Err("Enter an absolute local path.".into());
    }
    p.canonicalize()
        .map_err(|e| format!("{}: {e}", p.display()))
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Mount {
    pub id: String,
    pub path: PathBuf,
    pub folder: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Kernel {
    pub id: String,
    pub manifest: PathBuf,
    pub title: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Registry {
    pub mounts: Vec<Mount>,
    pub kernels: Vec<Kernel>,
}
impl Registry {
    pub fn mount(&mut self, p: PathBuf) -> Result<String> {
        let m = fs::metadata(&p).map_err(|e| e.to_string())?;
        if !m.is_dir() && (!m.is_file() || p.extension().and_then(|s| s.to_str()) != Some("rs")) {
            return Err("Register a folder or an individual .rs file.".into());
        }
        let id = format!("path-{}", hash(&p));
        if !self.mounts.iter().any(|m| m.id == id) {
            if self.mounts.len() >= 128 {
                return Err("At most 128 registered paths.".into());
            }
            self.mounts.push(Mount {
                id: id.clone(),
                path: p,
                folder: m.is_dir(),
            });
        }
        Ok(id)
    }
    pub fn kernel(&mut self, p: PathBuf) -> Result<String> {
        let p = if p.is_dir() {
            p.join("Cargo.toml")
                .canonicalize()
                .map_err(|e| e.to_string())?
        } else {
            p
        };
        if p.file_name().and_then(|x| x.to_str()) != Some("Cargo.toml") {
            return Err("Choose a Cargo.toml or its package directory.".into());
        }
        let manifest = read_text(&p, MAX_SOURCE)?
            .parse::<toml::Value>()
            .map_err(|e| e.to_string())?;
        let pkg = manifest
            .get("package")
            .and_then(|x| x.get("name"))
            .and_then(|n| n.as_str())
            .ok_or("Choose a package Cargo.toml, not a virtual workspace manifest.")?;
        let id = format!("cargo-{}", hash(&p));
        if !self.kernels.iter().any(|k| k.id == id) {
            if self.kernels.len() >= 128 {
                return Err("At most 128 registered kernels.".into());
            }
            self.kernels.push(Kernel {
                id: id.clone(),
                manifest: p.clone(),
                title: format!("{pkg} · {}", name(p.parent().unwrap_or(&p))),
            });
        }
        Ok(id)
    }
    pub fn resolve(&self, key: &str) -> Result<PathBuf> {
        let mut pieces = key.split('/');
        let id = pieces.next().ok_or("Missing registered path")?;
        let mount = self
            .mounts
            .iter()
            .find(|m| m.id == id)
            .ok_or("Select a registered path.")?;
        let root = mount.path.canonicalize().map_err(|e| e.to_string())?;
        if root != mount.path {
            return Err("Registered path changed. Register it again.".into());
        }
        let mut p = root.clone();
        for part in pieces {
            if !mount.folder
                || part.is_empty()
                || part == ".."
                || hidden(part)
                || part.contains(['\\', ':', '\0'])
            {
                return Err("Outside the registered path.".into());
            }
            p.push(part);
            if fs::symlink_metadata(&p)
                .map_err(|e| e.to_string())?
                .file_type()
                .is_symlink()
            {
                return Err("Symlinks are not browsable. Register the target explicitly.".into());
            }
        }
        if !p
            .canonicalize()
            .map_err(|e| e.to_string())?
            .starts_with(&root)
        {
            return Err("Outside the registered path.".into());
        }
        Ok(p)
    }
    pub fn list(&self, key: &str) -> Result<Vec<Value>> {
        if key.is_empty() {
            return Ok(self.mounts.iter().map(|m|json!({"name":name(&m.path),"location":m.path,"kind":if m.folder{"folder"}else{"rust"},"path":m.id})).collect());
        }
        let p = self.resolve(key)?;
        if !p.is_dir() {
            return Err("Choose a registered folder.".into());
        }
        let mut items = vec![];
        for item in fs::read_dir(p).map_err(|e| e.to_string())?.take(4000) {
            let item = item.map_err(|e| e.to_string())?;
            let Some(n) = item.file_name().into_string().ok() else {
                continue;
            };
            let kind = item.file_type().map_err(|e| e.to_string())?;
            if hidden(&n) || kind.is_symlink() || !(kind.is_file() || kind.is_dir()) {
                continue;
            }
            let label = if kind.is_dir() {
                "folder"
            } else if n.ends_with(".rs") {
                "rust"
            } else if n == "Cargo.toml" {
                "manifest"
            } else {
                "file"
            };
            items.push((
                kind.is_file(),
                n.to_lowercase(),
                json!({"name":n,"kind":label,"path":format!("{key}/{n}")}),
            ));
        }
        items.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        Ok(items.into_iter().take(400).map(|(_, _, v)| v).collect())
    }
    pub fn kernels(&self) -> Vec<Value> {
        std::iter::once(json!({"id":"std","name":"Standalone Rust"}))
            .chain(
                self.kernels
                    .iter()
                    .map(|k| json!({"id":k.id,"name":k.title,"manifest":k.manifest})),
            )
            .collect()
    }
    pub fn default_kernel(&self, path: &Path) -> String {
        self.kernels
            .iter()
            .filter_map(|k| {
                k.manifest
                    .parent()
                    .filter(|d| path.starts_with(d))
                    .map(|d| (d.components().count(), k))
            })
            .max_by_key(|(length, _)| *length)
            .map_or_else(|| "std".into(), |(_, k)| k.id.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exact_file_grant_never_opens_a_sibling() {
        let tmp = crate::runner::Scratch::new().unwrap();
        let file = tmp.0.join("book.rs");
        fs::write(&file, "fn main(){}").unwrap();
        fs::write(tmp.0.join("private.rs"), "private").unwrap();
        let mut grant = Registry::default();
        let id = grant.mount(file.canonicalize().unwrap()).unwrap();
        assert_eq!(grant.resolve(&id).unwrap(), file.canonicalize().unwrap());
        assert!(grant.resolve(&format!("{id}/private.rs")).is_err());
        assert!(grant.resolve(&format!("{id}/../private.rs")).is_err());
        assert!(grant.list(&id).is_err());
    }
}
