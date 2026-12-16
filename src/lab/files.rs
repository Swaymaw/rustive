use super::paths::{atomic, entropy, hidden, name, read_text, Registry, Result};
use serde_json::{json, Value};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

const BIN: &str = ".workbench-trash";

fn component(raw: &str) -> Result<&str> {
    if raw.is_empty()
        || raw.trim() != raw
        || raw.len() > 180
        || hidden(raw)
        || raw.chars().any(char::is_control)
        || raw.contains(['/', '\\', ':'])
    {
        return Err("Enter one visible file or folder name (no path separators).".into());
    }
    Ok(raw)
}
fn missing(p: &Path) -> Result<()> {
    match fs::symlink_metadata(p) {
        Ok(_) => Err("An entry already exists there.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}
fn root<'a>(registry: &'a Registry, rel: &str, allow_root: bool) -> Result<&'a Path> {
    let (key, child) = rel
        .split_once('/')
        .map_or((rel, None), |(m, p)| (m, Some(p)));
    let mount = registry
        .mounts
        .iter()
        .find(|m| m.id == key)
        .ok_or("Select a registered folder.")?;
    if !mount.folder {
        return Err(
            "Register the parent folder to manage files. A single-file grant only opens that file."
                .into(),
        );
    }
    if !allow_root && child.is_none() {
        return Err("A registered root cannot be renamed or moved to Trash.".into());
    }
    registry.resolve(key)?;
    Ok(&mount.path)
}
fn secure_dir(p: &Path, create: bool) -> Result<()> {
    if create && !p.exists() {
        let mut maker = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            maker.mode(0o700);
        }
        maker.create(p).map_err(|e| e.to_string())?;
    }
    let meta = fs::symlink_metadata(p).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.is_symlink() {
        return Err("Trash location is not a regular directory.".into());
    }
    Ok(())
}
fn move_entry(from: &Path, to: &Path) -> Result<()> {
    missing(to)?;
    if from.is_file() {
        // A new hard link cannot overwrite a newly created destination. Both
        // names are on the same mounted filesystem for normal operations.
        fs::hard_link(from, to).map_err(|e| format!("Moving {}: {e}", name(from)))?;
        if let Err(e) = fs::remove_file(from) {
            let _ = fs::remove_file(to);
            return Err(e.to_string());
        }
    } else {
        fs::rename(from, to).map_err(|e| e.to_string())?;
    }
    Ok(())
}
fn lookup(registry: &Registry, id: &str) -> Result<(PathBuf, Value)> {
    if id.len() != 48 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid Trash ID.".into());
    }
    for m in registry.mounts.iter().filter(|m| m.folder) {
        let dir = m.path.join(BIN);
        let entry = dir.join(id);
        if !entry.exists() {
            continue;
        }
        registry.resolve(&m.id)?;
        secure_dir(&dir, false)?;
        secure_dir(&entry, false)?;
        let v: Value = serde_json::from_str(&read_text(&entry.join("entry.json"), 16384)?)
            .map_err(|e| e.to_string())?;
        let original = v["path"]
            .as_str()
            .ok_or("Trash record has no original path")?;
        if original.split('/').next() != Some(m.id.as_str()) {
            return Err("Trash record does not match the registered folder.".into());
        }
        if fs::symlink_metadata(entry.join("item"))
            .map_err(|e| e.to_string())?
            .file_type()
            .is_symlink()
        {
            return Err("Trash contains an unsupported symlink.".into());
        }
        return Ok((entry, v));
    }
    Err("Trash entry no longer exists.".into())
}
pub fn trash_list(registry: &Registry) -> Vec<Value> {
    let mut out = vec![];
    for m in registry.mounts.iter().filter(|m| m.folder) {
        if registry.resolve(&m.id).is_err() {
            continue;
        }
        let dir = m.path.join(BIN);
        if secure_dir(&dir, false).is_err() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.filter_map(|e| e.ok()).take(1024) {
                let id = name(&entry.path());
                if let Ok((_, v)) = lookup(registry, &id) {
                    out.push(v);
                }
            }
        }
    }
    out.sort_by(|a, b| b["time"].as_u64().cmp(&a["time"].as_u64()));
    out
}
pub fn action(registry: &Registry, cmd: &Value) -> Result<Value> {
    let action = cmd["action"].as_str().unwrap_or("");
    let rel = cmd["path"].as_str().unwrap_or("");
    match action {
        "create_path" => {
            root(registry, rel, true)?;
            let parent = registry.resolve(rel)?;
            if !parent.is_dir() {
                return Err("Choose a folder to create inside.".into());
            }
            let n = component(cmd["name"].as_str().unwrap_or(""))?;
            let out = parent.join(n);
            if cmd["kind"] == "folder" {
                fs::create_dir(&out).map_err(|e| e.to_string())?;
            } else {
                let extension = out.extension().and_then(|s| s.to_str()).unwrap_or("");
                let mut file = OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&out)
                    .map_err(|e| e.to_string())?;
                if extension == "rs" {
                    if let Err(e) = file.write_all(b"fn main() {\n    // %% First cell\n\n}\n") {
                        drop(file);
                        let _ = fs::remove_file(out);
                        return Err(e.to_string());
                    }
                }
            }
            Ok(json!({"ok":true,"path":format!("{rel}/{n}")}))
        }
        "rename_path" => {
            root(registry, rel, false)?;
            let file = registry.resolve(rel)?;
            let n = component(cmd["name"].as_str().unwrap_or(""))?;
            let destination = file.parent().ok_or("No containing folder")?.join(n);
            move_entry(&file, &destination)?;
            let parent = rel.rsplit_once('/').unwrap().0;
            Ok(json!({"ok":true,"path":format!("{parent}/{n}")}))
        }
        "delete_path" => {
            root(registry, rel, false)?;
            let file = registry.resolve(rel)?;
            if cmd["confirm"] != true {
                return Err("Confirm moving this entry to the host OS Trash.".into());
            }
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            {
                trash::delete(&file).map_err(|e|format!("Host Trash could not accept this item; nothing was permanently deleted: {e}"))?;
                Ok(json!({"ok":true,"destination":"system-trash"}))
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
            {
                let _ = file;
                Err("Host OS Trash is not available on this platform. No file was deleted.".into())
            }
        }
        "trash_path" => {
            let mount = root(registry, rel, false)?;
            let file = registry.resolve(rel)?;
            let dir = mount.join(BIN);
            secure_dir(&dir, true)?;
            let id = entropy()?;
            let entry = dir.join(&id);
            secure_dir(&entry, true)?;
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let meta = json!({"id":id,"name":name(&file),"path":rel,"time":time});
            atomic(&entry.join("entry.json"), meta.to_string().as_bytes(), None)?;
            if let Err(e) = move_entry(&file, &entry.join("item")) {
                let _ = fs::remove_file(entry.join("entry.json"));
                let _ = fs::remove_dir(&entry);
                return Err(e);
            }
            Ok(json!({"ok":true,"id":id}))
        }
        "restore_path" => {
            let (entry, record) = lookup(registry, cmd["id"].as_str().unwrap_or(""))?;
            let original = record["path"].as_str().ok_or("Missing original path")?;
            let (parent, n) = original.rsplit_once('/').ok_or("Missing original folder")?;
            let dest = registry.resolve(parent)?.join(component(n)?);
            move_entry(&entry.join("item"), &dest)?;
            let _ = fs::remove_file(entry.join("entry.json"));
            let _ = fs::remove_dir(entry);
            Ok(json!({"ok":true,"path":original}))
        }
        _ => Err("Unknown file operation.".into()),
    }
}
