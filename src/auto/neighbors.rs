//! Module paths normally resolve beside the Rust input. The worker source is
//! written elsewhere, so make only file-backed top-level module paths explicit.
use std::{
    collections::BTreeSet,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};
use syn::{spanned::Spanned, Expr, Item, Lit, Meta};

pub fn link(source: &str, notebook: &Path) -> Result<(String, Vec<PathBuf>), String> {
    let parsed = syn::parse_file(source).map_err(|e| e.to_string())?;
    let parent = notebook
        .parent()
        .ok_or("Notebook has no surrounding folder")?;
    let offset = source.strip_prefix('\u{feff}').map_or(0, |_| 3)
        + parsed.shebang.as_ref().map_or(0, String::len);
    let mut edits = vec![];
    let mut roots = vec![];
    for item in parsed.items {
        let Item::Mod(item) = item else { continue };
        if item.content.is_some() {
            continue;
        }
        let stem = item.ident.to_string();
        let stem = stem.strip_prefix("r#").unwrap_or(&stem);
        let attr = item.attrs.iter().find(|a| a.path().is_ident("path"));
        let chosen = if let Some(a) = attr {
            let Meta::NameValue(v) = &a.meta else {
                return Err("Use #[path = \"relative.rs\"] for a sibling module.".into());
            };
            let Expr::Lit(lit) = &v.value else {
                return Err("Module path must be a string literal.".into());
            };
            let Lit::Str(s) = &lit.lit else {
                return Err("Module path must be a string literal.".into());
            };
            let file = parent.join(s.value());
            file.is_file().then_some(file)
        } else {
            let file = parent.join(format!("{stem}.rs"));
            let dir = parent.join(stem).join("mod.rs");
            if file.is_file() && dir.is_file() {
                return Err(format!("Both {stem}.rs and {stem}/mod.rs exist."));
            }
            [file, dir].into_iter().find(|p| p.is_file())
        };
        let Some(chosen) = chosen else {
            roots.push(parent.join(format!("{stem}.rs")));
            roots.push(parent.join(stem));
            continue;
        };
        let chosen = chosen.canonicalize().map_err(|e| e.to_string())?;
        let writable_root = parent.canonicalize().map_err(|e| e.to_string())?;
        if !chosen.starts_with(&writable_root) {
            return Err(format!("Module {stem} is outside the notebook folder. Use a Cargo kernel to link another project."));
        }
        let name = chosen.to_str().ok_or("Module path is not valid UTF-8")?;
        let mut replacement = format!("#[path = {name:?}] ");
        let (start, end) = if let Some(a) = attr {
            let r = a.span().byte_range();
            let start = r.start + offset;
            let end = r.end + offset;
            for _ in source[start..end].bytes().filter(|&b| b == b'\n') {
                replacement.push('\n');
            }
            (start, end)
        } else {
            let start = item.span().byte_range().start + offset;
            (start, start)
        };
        edits.push((start, end, replacement));
        roots.push(chosen.clone());
        if chosen.file_name().is_some_and(|n| n == "mod.rs") {
            if let Some(dir) = chosen.parent() {
                roots.push(dir.to_owned());
            }
        } else if let Some(dir) = chosen.parent() {
            let sub = dir.join(stem);
            if sub.is_dir() {
                roots.push(sub);
            }
        }
    }
    edits.sort_by_key(|e| e.0);
    let mut output = source.to_owned();
    for (start, end, value) in edits.into_iter().rev() {
        output.replace_range(start..end, &value);
    }
    Ok((output, roots))
}

pub fn stamp(roots: &[PathBuf]) -> Result<u64, String> {
    let mut files = BTreeSet::new();
    let mut queued = roots.to_vec();
    let mut visited = 0;
    while let Some(p) = queued.pop() {
        visited += 1;
        if visited > 4096 {
            return Err(
                "Sibling module scan exceeds 4,096 paths; use a Cargo kernel for this project."
                    .into(),
            );
        }
        let m = match fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                files.insert(p);
                continue;
            }
            Err(e) => return Err(e.to_string()),
        };
        if m.is_symlink() {
            continue;
        }
        if m.is_dir() {
            for entry in fs::read_dir(&p).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let name = entry.file_name();
                if name
                    .to_str()
                    .is_some_and(|s| !s.starts_with('.') && s != "target")
                {
                    queued.push(entry.path());
                }
            }
        } else if p.extension().is_some_and(|e| e == "rs") {
            files.insert(p);
        }
    }
    let mut sum = std::collections::hash_map::DefaultHasher::new();
    for file in files {
        file.hash(&mut sum);
        match fs::read(file) {
            Ok(data) => data.hash(&mut sum),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0u8.hash(&mut sum),
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(sum.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_module_without_adding_source_lines_and_detects_edits() {
        let tmp = crate::runner::Scratch::new().unwrap();
        let notebook = tmp.0.join("notebook.rs");
        let module = tmp.0.join("helper.rs");
        fs::write(&module, "pub fn value()->u32{1}").unwrap();
        let source = "mod helper;\nfn main(){println!(\"{}\",helper::value());}\n";
        let (worker, inputs) = link(source, &notebook).unwrap();
        assert!(worker.starts_with("#[path = "));
        assert_eq!(worker.lines().count(), source.lines().count());
        let old = stamp(&inputs).unwrap();
        fs::write(module, "pub fn value()->u32{2}").unwrap();
        assert_ne!(old, stamp(&inputs).unwrap());
    }
}
