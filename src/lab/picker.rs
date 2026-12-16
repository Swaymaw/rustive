use super::paths::{abs, hidden, name, read_text, Registry, Result};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

pub fn browse(cmd: &Value) -> Result<Value> {
    let mode = cmd["mode"].as_str().unwrap_or("folder");
    if !matches!(mode, "folder" | "notebook" | "kernel") {
        return Err("Unknown picker mode.".into());
    }
    let start = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|h| h.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .ok_or("No starting folder for the picker.")?;
    let folder = match cmd["directory"].as_str() {
        Some(s) => abs(s)?,
        None => start.canonicalize().map_err(|e| e.to_string())?,
    };
    if !folder.is_dir() {
        return Err("Choose a local folder.".into());
    }
    if folder
        .components()
        .any(|c| matches!(c,std::path::Component::Normal(n) if n.to_str().is_some_and(hidden)))
    {
        return Err("Hidden and build folders are not shown by the picker.".into());
    }
    let mut items = vec![];
    let mut truncated = false;
    for entry in fs::read_dir(&folder)
        .map_err(|e| format!("Opening folder: {e}"))?
        .enumerate()
    {
        let (i, entry) = entry;
        if i >= 3000 {
            truncated = true;
            break;
        }
        let Ok(entry) = entry else { continue };
        let filename = entry.file_name();
        let Some(n) = filename.to_str() else { continue };
        let Ok(ty) = entry.file_type() else { continue };
        if hidden(n) || ty.is_symlink() {
            continue;
        }
        let kind = if ty.is_dir() {
            "folder"
        } else if ty.is_file()
            && ((mode == "notebook" && n.ends_with(".rs"))
                || (mode == "kernel" && n == "Cargo.toml"))
        {
            "file"
        } else {
            continue;
        };
        items.push((
            kind != "folder",
            n.to_lowercase(),
            json!({"name":n,"kind":kind,"absolute":entry.path()}),
        ));
    }
    items.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    truncated |= items.len() > 400;
    let cwd = std::env::current_dir()
        .ok()
        .and_then(|p| p.canonicalize().ok());
    let home = start.canonicalize().ok();
    Ok(
        json!({"ok":true,"directory":folder,"parent":folder.parent(),"home":home,"cwd":cwd,
        "entries":items.into_iter().take(400).map(|(_,_,v)|v).collect::<Vec<_>>(),"truncated":truncated}),
    )
}

pub fn discover(registry: &Registry) -> Value {
    let mut hits = vec![];
    let mut todo = registry
        .mounts
        .iter()
        .filter(|m| m.folder && registry.resolve(&m.id).is_ok())
        .map(|m| (m.path.clone(), 0))
        .collect::<Vec<_>>();
    let mut seen = std::collections::BTreeSet::<PathBuf>::new();
    let mut visited = 0;
    let mut truncated = false;
    while let Some((dir, depth)) = todo.pop() {
        if depth > 16 {
            truncated = true;
            continue;
        }
        if !seen.insert(dir.clone()) {
            continue;
        }
        let manifest = dir.join("Cargo.toml");
        if fs::symlink_metadata(&manifest).is_ok_and(|m| m.is_file() && !m.is_symlink()) {
            if let Some(pkg) = read_text(&manifest, 128 * 1024)
                .ok()
                .and_then(|s| s.parse::<toml::Value>().ok())
                .and_then(|v| v.get("package")?.get("name")?.as_str().map(str::to_owned))
            {
                hits.push(json!({"name":pkg,"path":manifest,"folder":name(&dir),"registered":registry.kernels.iter().any(|k|k.manifest==manifest)}));
                if hits.len() >= 200 {
                    truncated = true;
                    break;
                }
            }
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for item in entries.filter_map(|e| e.ok()) {
                visited += 1;
                if visited > 10000 {
                    truncated = true;
                    break;
                }
                if item
                    .file_type()
                    .is_ok_and(|t| t.is_dir() && !t.is_symlink())
                    && !hidden(&name(&item.path()))
                {
                    todo.push((item.path(), depth + 1));
                }
            }
        }
        if visited > 10000 {
            break;
        }
    }
    hits.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    json!({"ok":true,"items":hits,"truncated":truncated})
}
