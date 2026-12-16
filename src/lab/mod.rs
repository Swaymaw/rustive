mod extensions;
mod files;
mod history;
mod paths;
mod picker;
mod registry;
mod theme;

use crate::{auto::Session, notebook::Notebook, notebook_edit, runner};
use paths::{abs, atomic, entropy, hash, name, read, read_text, Registry, Result, MAX_SOURCE};
use registry::Recipes;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const LIMIT: usize = 7 * MAX_SOURCE;
const MAX_SESSIONS: usize = 10;

/// Reuse the Lab's Cargo projection for a one-off or interactive terminal session.
pub(crate) fn cli_cargo_recipe(path: &Path, manifest: &Path, root: &Path) -> Result<PathBuf> {
    let manifest = manifest
        .canonicalize()
        .map_err(|e| format!("Cannot open Cargo manifest: {e}"))?;
    if manifest.file_name().and_then(|name| name.to_str()) != Some("Cargo.toml")
        || !manifest.is_file()
    {
        return Err("Select a package Cargo.toml.".into());
    }
    let kernel = paths::Kernel {
        id: "cli".into(),
        manifest,
        title: "CLI Cargo".into(),
    };
    let (_, recipe) = Recipes::new().recipe(&kernel, path, root)?;
    let out = root.join("cli-kernel.json");
    atomic(&out, recipe.to_string().as_bytes(), None)?;
    Ok(out)
}

struct Runtime {
    generation: String,
    session: Session,
    previous: BTreeMap<u64, Value>,
    last: BTreeMap<u64, Value>,
}

struct Lab {
    registry: Registry,
    recipes: Recipes,
    state: PathBuf,
    temp: runner::Scratch,
    sessions: BTreeMap<(PathBuf, String), Runtime>,
    order: VecDeque<(PathBuf, String)>,
    theme: Value,
    extensions: extensions::Extensions,
    text_edit: bool,
    history: history::History,
    cell_history: history::CellHistory,
}

fn flag(v: &Value, k: &str) -> Result<String> {
    v[k].as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("Missing {k}"))
}

impl Lab {
    fn new(state: PathBuf, text_edit: bool, extension_dirs: &[PathBuf]) -> Result<Self> {
        fs::create_dir_all(&state).map_err(|e| e.to_string())?;
        let registry_file = state.join("registry.json");
        let registry = if registry_file.exists() {
            serde_json::from_str(&read_text(&registry_file, MAX_SOURCE)?)
                .map_err(|e| format!("Registry could not be read: {e}"))?
        } else {
            Registry::default()
        };
        let theme_file = state.join("theme.json");
        let theme = theme::load(&theme_file)?;
        if !theme_file.exists() {
            theme::store(&theme_file, theme.clone())?;
        }
        let extensions = extensions::Extensions::load(extension_dirs, &state)?;
        Ok(Self {
            registry,
            recipes: Recipes::new(),
            state,
            temp: runner::Scratch::new().map_err(|e| e.to_string())?,
            sessions: BTreeMap::new(),
            order: VecDeque::new(),
            theme,
            extensions,
            text_edit,
            history: history::History::default(),
            cell_history: history::CellHistory::default(),
        })
    }
    fn persist(&self) -> Result<()> {
        atomic(
            &self.state.join("registry.json"),
            serde_json::to_string_pretty(&self.registry)
                .map_err(|e| e.to_string())?
                .as_bytes(),
            None,
        )
    }
    fn listing(&self, rel: &str) -> Result<Value> {
        Ok(
            json!({"ok":true,"entries":self.registry.list(rel)?,"kernels":self.registry.kernels(),"mounts":self.registry.mounts,"theme":self.theme,"text_edit":self.text_edit,"extensions":self.extensions.list(&self.theme)}),
        )
    }
    fn update_registry<F: FnOnce(&mut Registry) -> Result<String>>(
        &mut self,
        mutate: F,
    ) -> Result<String> {
        let old = self.registry.clone();
        let id = match mutate(&mut self.registry) {
            Ok(id) => id,
            Err(e) => {
                self.registry = old;
                return Err(e);
            }
        };
        if let Err(e) = self.persist() {
            self.registry = old;
            return Err(e);
        }
        Ok(id)
    }
    fn session(&mut self, path: &Path, key: &str) -> Result<&mut Runtime> {
        let native = key.starts_with("native:");
        let base = key.strip_prefix("native:").unwrap_or(key);
        let (generation, cfg) = if base == "std" {
            (key.into(), None)
        } else {
            let kernel = self
                .registry
                .kernels
                .iter()
                .find(|k| k.id == base)
                .ok_or("Register or select a Cargo kernel.")?;
            let (gen, cfg) = self.recipes.recipe(kernel, path, &self.temp.0)?;
            (gen, Some(cfg))
        };
        let id = (path.to_owned(), key.to_owned());
        self.order.retain(|v| *v != id);
        self.order.push_back(id.clone());
        if !self
            .sessions
            .get(&id)
            .is_some_and(|rt| rt.generation == generation)
        {
            let old = self
                .sessions
                .remove(&id)
                .map(|r| r.last)
                .unwrap_or_default();
            let recipe = cfg
                .map(|cfg| -> Result<PathBuf> {
                    let file = self.temp.0.join(format!("recipe-{}.json", entropy()?));
                    atomic(&file, cfg.to_string().as_bytes(), None)?;
                    Ok(file)
                })
                .transpose()?;
            let session = Session::new(path, recipe.as_deref()).map(|mut s| {
                s.prefer_native(native);
                s
            });
            if let Some(file) = recipe {
                let _ = fs::remove_file(file);
            }
            self.sessions.insert(
                id.clone(),
                Runtime {
                    generation,
                    session: session?,
                    previous: old,
                    last: BTreeMap::new(),
                },
            );
        }
        while self.order.len() > MAX_SESSIONS {
            if let Some(old) = self.order.pop_front() {
                self.sessions.remove(&old);
            }
        }
        self.sessions
            .get_mut(&id)
            .ok_or_else(|| "Session was not created.".into())
    }
    fn request(&mut self, v: Value) -> Result<Value> {
        let action = flag(&v, "action")?;
        let rel = v["path"].as_str().unwrap_or("").to_owned();
        match action.as_str() {
            "start" | "rescan" => {
                let mut list = self.listing(&rel)?;
                list["discovered"] = picker::discover(&self.registry);
                return Ok(list);
            }
            "tree" => return self.listing(&rel),
            "picker" => return picker::browse(&v),
            "scan_kernels" => return Ok(picker::discover(&self.registry)),
            "mount" | "register_kernel" => {
                let p = abs(&flag(&v, "absolute")?)?;
                let id = if action == "mount" {
                    self.update_registry(|r| r.mount(p))?
                } else {
                    self.update_registry(|r| r.kernel(p))?
                };
                let mut state = self.listing("")?;
                state["id"] = json!(id);
                state["discovered"] = picker::discover(&self.registry);
                return Ok(state);
            }
            "unmount" | "unregister_kernel" => {
                let id = flag(&v, "id")?;
                self.update_registry(|r| {
                    if action == "unmount" {
                        r.mounts.retain(|m| m.id != id);
                    } else {
                        r.kernels.retain(|k| k.id != id);
                    }
                    Ok(id.clone())
                })?;
                // Free references and compiled workers when access is removed.
                if action == "unregister_kernel" {
                    self.sessions.retain(|(_, kernel), _| kernel != &id);
                    self.order.retain(|(_, kernel)| kernel != &id);
                } else {
                    self.sessions.clear();
                    self.order.clear();
                }
                return self.listing("");
            }
            "theme" => {
                return Ok(
                    json!({"ok":true,"theme":self.theme,"defaults":theme::defaults(),"extensions":self.extensions.list(&self.theme)}),
                )
            }
            "save_theme" => {
                self.theme = theme::store(&self.state.join("theme.json"), v["theme"].clone())?;
                self.extensions.revoke();
                return Ok(
                    json!({"ok":true,"theme":self.theme,"extensions":self.extensions.list(&self.theme)}),
                );
            }
            "extension_setup" => return self.extensions.setup(&v, &self.theme),
            "extension_enable" => {
                let id = flag(&v, "id")?;
                let status = self
                    .extensions
                    .setup(&json!({"id":id,"operation":"status"}), &self.theme)?;
                if status["phase"] != "ready" {
                    return Err("Finish connecting the extension before enabling it.".into());
                }
                let mut config = self.theme.clone();
                config["extensions"][&id] = json!(true);
                self.theme = theme::store(&self.state.join("theme.json"), config)?;
                self.extensions.revoke();
                return Ok(
                    json!({"ok":true,"theme":self.theme,"extensions":self.extensions.list(&self.theme)}),
                );
            }
            "extension_preview" => return self.extensions.preview(&v, &self.theme),
            "extension_run" => return self.extensions.run(&v, &self.theme),
            "copy_path" => {
                let real = self.registry.resolve(&rel)?;
                return Ok(json!({"ok":true,"absolute":real}));
            }
            "trash_list" => {
                return Ok(json!({"ok":true,"entries":files::trash_list(&self.registry)}))
            }
            "create_path" | "rename_path" | "delete_path" | "trash_path" | "restore_path" => {
                let old = if matches!(
                    action.as_str(),
                    "rename_path" | "delete_path" | "trash_path"
                ) {
                    self.registry.resolve(&rel).ok()
                } else {
                    None
                };
                let answer = files::action(&self.registry, &v)?;
                if let Some(path) = old {
                    self.history.clear(&path);
                    self.cell_history.clear(&path);
                }

                if matches!(
                    action.as_str(),
                    "rename_path" | "delete_path" | "trash_path"
                ) {
                    self.sessions.retain(|(file, _), _| file.exists());
                    self.order.retain(|(file, _)| file.exists());
                }
                return Ok(answer);
            }
            "open"
            | "save"
            | "run"
            | "run_all"
            | "run_with_prerequisites"
            | "reset"
            | "undo"
            | "add_cell"
            | "delete_cell"
            | "move_cell"
            | "save_cell"
            | "save_markdown"
            | "undo_cell"
            | "redo_cell"
            | "format"
            | "format_cell" => {}
            _ => return Err("Unknown Lab action.".into()),
        }
        let file = self.registry.resolve(&rel)?;
        let title = name(&file);
        if file.extension().and_then(|s| s.to_str()) != Some("rs") {
            let editable = self.text_edit;
            if matches!(action.as_str(), "save" | "undo") && !editable {
                return Err("Text editing is disabled in this Lab session.".into());
            }
            if !matches!(action.as_str(), "open" | "save" | "undo") {
                return Err("Only Rust notebooks can run or be formatted.".into());
            }
            let data = read(&file, 128 * 1024)?;
            let mut revision = hash(&data);
            let mut preview =
                String::from_utf8(data.clone()).map_err(|_| "Lab only previews UTF-8 text.")?;
            if preview.contains('\0') {
                return Err("Lab only previews text files.".into());
            }
            if matches!(action.as_str(), "save" | "undo") {
                if v["revision"].as_str() != Some(&revision) {
                    return Err("Source changed on disk. Reopen it before saving.".into());
                }
                if action == "undo" {
                    preview = self.history.undo(&file, &data)?;
                    revision = hash(preview.as_bytes());
                } else {
                    preview = flag(&v, "source")?;
                    if preview.len() > 128 * 1024 || preview.contains('\0') {
                        return Err("Text exceeds 128 KiB or contains a NUL byte.".into());
                    }
                    if String::from_utf8_lossy(&data).contains("\r\n")
                        && !String::from_utf8_lossy(&data)
                            .replace("\r\n", "")
                            .contains('\n')
                    {
                        preview = preview.replace("\r\n", "\n").replace('\n', "\r\n");
                    }
                    atomic(&file, preview.as_bytes(), Some(&data))?;
                    self.history
                        .record(&file, &data, preview.as_bytes(), "text edit");
                    revision = hash(preview.as_bytes());
                }
            }
            return Ok(
                json!({"ok":true,"path":rel,"name":title,"preview":preview,"source":preview,
                "editable":editable,"undo":self.history.label(&file),"revision":revision,"markdown":file.extension().and_then(|s|s.to_str())==Some("md")}),
            );
        }
        let key = v["kernel"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| self.registry.default_kernel(&file));
        let base_key = key.strip_prefix("native:").unwrap_or(&key);
        let kernel = self.registry.kernels.iter().find(|k| k.id == base_key);
        if base_key != "std" && kernel.is_none() {
            return Err("The Cargo kernel is not registered.".into());
        }
        let kernel_name = kernel.map_or("Standalone Rust".into(), |k| k.title.clone());
        let before = read(&file, MAX_SOURCE)?;
        let mut revision = hash(&before);
        if action != "open" && v["revision"].as_str() != Some(&revision) {
            return Err("Source changed on disk. Reopen the file before saving or running.".into());
        }
        let mut source =
            String::from_utf8(before.clone()).map_err(|_| "Rust source must be UTF-8.")?;
        if action == "format_cell" || (action == "format" && v["preview"] == true) {
            let draft = flag(&v, "source")?;
            let edition = self.edition(kernel.cloned(), &file)?;
            let formatted = rustfmt(&file, &draft, &edition, action == "format_cell")?;
            return Ok(json!({"ok":true,"formatted":formatted}));
        }
        let prior_layout = Notebook::parse(source.clone()).ok();
        let prior_ids = prior_layout.as_ref().map(|layout| {
            self.cell_history
                .layout(&file, &revision, layout.cells.len())
        });
        let position = v["cell"]
            .as_u64()
            .and_then(|n| n.checked_sub(1))
            .and_then(|n| usize::try_from(n).ok());
        let selected = position.and_then(|i| prior_layout.as_ref()?.cells.get(i));
        use history::CellDirection;
        let mut replayed = None;
        let mut write = false;
        match action.as_str() {
            "save" => {
                source = flag(&v, "source")?;
                write = true;
            }
            "save_cell" => {
                let cell = selected.ok_or("Cell does not exist.")?;
                let start = cell.body_start(&source);
                let mut replacement = flag(&v, "source")?;
                if replacement.contains('\0') {
                    return Err("Rust source contains a NUL byte.".into());
                }
                if cell.end != source.len()
                    && !replacement.is_empty()
                    && !replacement.ends_with('\n')
                {
                    replacement.push('\n');
                }
                source.replace_range(start..cell.end, &replacement);
                write = true;
            }
            "undo_cell" | "redo_cell" => {
                let cell = selected.ok_or("Cell does not exist.")?;
                let direction = if action == "undo_cell" {
                    CellDirection::Undo
                } else {
                    CellDirection::Redo
                };
                let id = prior_ids
                    .as_ref()
                    .and_then(|ids| ids.get(position?))
                    .ok_or("Cell does not exist.")?;
                let span = cell.body_start(&source)..cell.end;
                let (index, replacement) = self
                    .cell_history
                    .candidate(*id, &source[span.clone()], direction)
                    .ok_or(if direction == CellDirection::Undo {
                        "No saved edit for this cell to undo."
                    } else {
                        "No saved edit for this cell to redo."
                    })?;
                replayed = Some((index, source[span.clone()].to_owned()));
                // An old last cell may have shared a line with the closing
                // brace. If it has since moved or a new cell follows it, its
                // restored body needs a newline before the next delimiter.
                if !replacement.is_empty()
                    && !replacement.ends_with('\n')
                    && selected.is_some_and(|slot| {
                        prior_layout.as_ref().is_some_and(|layout| {
                            layout
                                .cells
                                .last()
                                .is_some_and(|last| last.start != slot.start)
                        })
                    })
                {
                    source.replace_range(span, &format!("{replacement}\n"));
                } else {
                    source.replace_range(span, replacement);
                }
                write = true;
            }
            "add_cell" | "delete_cell" | "move_cell" | "save_markdown" => {
                source = notebook_edit::apply(&source, &action, &v)?;
                write = true;
            }
            "undo" => {
                source = self.history.undo(&file, &before)?;
                revision = hash(source.as_bytes());
            }
            "format" => {
                let edition = self.edition(kernel.cloned(), &file)?;
                source = rustfmt(&file, &source, &edition, false)?;
                write = true;
            }
            _ => {}
        }
        if write {
            if before.windows(2).any(|x| x == b"\r\n")
                && !String::from_utf8_lossy(&before)
                    .replace("\r\n", "")
                    .contains('\n')
            {
                source = source.replace("\r\n", "\n").replace('\n', "\r\n");
            }
            if source.len() > MAX_SOURCE {
                return Err("Notebook exceeds 1 MiB.".into());
            }
            let next_layout = Notebook::parse(source.clone()).ok();
            if next_layout.as_ref().is_some_and(|n| n.cells.len() > 128) {
                return Err("At most 128 cells are supported.".into());
            }
            let localized_body = if matches!(
                action.as_str(),
                "save_cell" | "save_markdown" | "undo_cell" | "redo_cell"
            ) {
                let prior = std::str::from_utf8(&before).map_err(|e| e.to_string())?;
                let selected = selected.ok_or("Cell does not exist.")?;
                let next = next_layout
                    .as_ref()
                    .and_then(|n| n.cells.get(position?))
                    .ok_or(
                    "Keep cell delimiters intact; use Edit source to change notebook structure.",
                )?;
                if prior[..selected.start] != source[..next.start]
                    || prior[selected.end..] != source[next.end..]
                    || prior_layout.as_ref().map(|l| l.cells.len())
                        != next_layout.as_ref().map(|l| l.cells.len())
                {
                    return Err("Keep cell delimiters intact; use Edit source to change notebook structure.".into());
                }
                Some(&source[next.body_start(&source)..next.end])
            } else {
                None
            };
            atomic(&file, source.as_bytes(), Some(&before))?;
            if let Some((index, body_before)) = replayed {
                self.cell_history.complete(
                    index,
                    body_before,
                    localized_body.expect("guarded cell history"),
                );
            }
            let label = match action.as_str() {
                "add_cell" => "add cell",
                "delete_cell" => "delete cell",
                "move_cell" => "move cell",
                "save_markdown" => "Markdown edit",
                "format" => "format",
                "undo_cell" => "cell undo",
                "redo_cell" => "cell redo",
                _ => "source edit",
            };
            self.history
                .record(&file, &before, source.as_bytes(), label);
            revision = hash(source.as_bytes());
            if let (Some(ids), Some(next)) = (prior_ids, next_layout) {
                if let Some(ids) = self.cell_history.transition(
                    ids,
                    next.cells.len(),
                    &action,
                    position,
                    v["where"] == "above",
                    v["direction"] == "up",
                ) {
                    if matches!(action.as_str(), "save_cell" | "save_markdown") {
                        if let (Some(i), Some(prior_cell)) = (position, selected) {
                            let next_cell = &next.cells[i];
                            let prior = std::str::from_utf8(&before).map_err(|e| e.to_string())?;
                            self.cell_history.record(
                                ids[i],
                                &prior[prior_cell.body_start(prior)..prior_cell.end],
                                &source[next_cell.body_start(&source)..next_cell.end],
                            );
                        }
                    }
                    self.cell_history.store(&file, &revision, &ids);
                }
            }
        }
        let layout = Notebook::parse(source.clone()).ok();
        let cell_features = layout.as_ref().map(|layout| {
            self.cell_history
                .layout(&file, &revision, layout.cells.len())
                .into_iter()
                .zip(&layout.cells)
                .map(|(id, slot)| {
                    let current = &source[slot.body_start(&source)..slot.end];
                    (
                        id,
                        self.cell_history
                            .candidate(id, current, CellDirection::Undo)
                            .is_some(),
                        self.cell_history
                            .candidate(id, current, CellDirection::Redo)
                            .is_some(),
                    )
                })
                .collect::<Vec<_>>()
        });
        let undo = self.history.label(&file).map(str::to_owned);
        let native = key.starts_with("native:") || crate::native::marker(&source);
        let key = if native && !key.starts_with("native:") {
            format!("native:{key}")
        } else {
            key
        };
        let kernel_name = if native {
            format!("Native Rust · {kernel_name}")
        } else {
            kernel_name
        };
        let describe = |state: &mut Value| {
            state["undo"] = json!(undo);
            state["kernel"] = json!(key);
            state["kernel_name"] = json!(kernel_name);
            state["path"] = json!(rel);
            state["name"] = json!(title);
            state["source"] = json!(source);
            state["revision"] = json!(revision);
        };
        let session = match self.session(&file, &key) {
            Ok(r) => r,
            Err(error) => {
                let mut state = json!({"ok":false,"error":error,"cells":[]});
                describe(&mut state);
                return Ok(state);
            }
        };
        let command = json!({"action":match action.as_str(){"run"=>"run","run_all"=>"run_all","run_with_prerequisites"=>"run_with_prerequisites","reset"=>"reset",_=>"state"},"cell":v["cell"],"expected_source":source});
        let mut state = session.session.dispatch(command);
        if hash(&read(&file, MAX_SOURCE)?) != revision {
            return Err("Source changed during this action. Reopen it.".into());
        }
        if action == "reset" {
            session.previous.clear();
        }
        if let Some(cells) = state["cells"].as_array_mut() {
            for c in cells.iter_mut() {
                if let Some(&(id, undo, redo)) = c["number"]
                    .as_u64()
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|n| usize::try_from(n).ok())
                    .and_then(|i| cell_features.as_ref()?.get(i))
                {
                    c["id"] = json!(id);
                    c["undo"] = json!(undo);
                    c["redo"] = json!(redo);
                }
                if !c["cached"].as_bool().unwrap_or_default() && c["last"].is_null() {
                    if let Some(old) = c["number"]
                        .as_u64()
                        .and_then(|i| session.previous.get(&i))
                        .filter(|x| x["label"] == c["label"] && x["id"] == c["id"])
                    {
                        c["last"] = old["last"].clone();
                        c["stale"] = json!(!c["last"].is_null());
                    }
                }
            }
            session.last = cells
                .iter()
                .filter_map(|c| c["number"].as_u64().map(|n| (n, c.clone())))
                .collect();
        }
        state["generation"] = json!(session.generation);
        describe(&mut state);
        Ok(state)
    }
    fn edition(&mut self, k: Option<paths::Kernel>, notebook: &Path) -> Result<String> {
        if let Some(k) = k {
            let (_, config) = self.recipes.recipe(&k, notebook, &self.temp.0)?;
            flag(&config, "edition")
        } else {
            Ok("2021".into())
        }
    }
}

fn rustfmt(path: &Path, source: &str, edition: &str, fragment: bool) -> Result<String> {
    if source.len() > MAX_SOURCE {
        return Err("Source exceeds 1 MiB.".into());
    }
    let scratch = runner::Scratch::new().map_err(|e| e.to_string())?;
    let input = scratch.0.join("input");
    // rustfmt indents block-comment contents, which changes the meaning
    // of Markdown (in particular headings and fenced code). Preserve the
    // exact payload outside the formatter and restore it afterwards.
    let mut notes = Vec::new();
    let text = if fragment {
        format!("fn __rnb_format() {{\n{source}\n}}\n")
    } else if let Ok(layout) = crate::notebook::Notebook::parse(source.to_owned()) {
        let mut masked = source.to_owned();
        let nonce = entropy()?;
        for (i, cell) in layout.cells.iter().enumerate().rev() {
            if notebook_edit::markdown_label(&cell.label).is_none() {
                continue;
            }
            notebook_edit::markdown(&source[cell.start..cell.end])?;
            let content = cell.start
                + source[cell.start..cell.end]
                    .find('\n')
                    .ok_or("Malformed Markdown header")?
                + 1;
            let token = format!("// __rnb_note_{nonce}_{i}__");
            notes.push((
                token.clone(),
                source[content..cell.end]
                    .trim_end_matches(['\r', '\n'])
                    .to_owned(),
            ));
            masked.replace_range(content..cell.end, &format!("    {token}\n\n"));
        }
        masked
    } else {
        source.to_owned()
    };
    fs::write(&input, text).map_err(|e| e.to_string())?;
    let formatter = std::env::var_os("RUSTFMT").unwrap_or_else(|| "rustfmt".into());
    let result = Command::new(formatter)
        .current_dir(path.parent().ok_or("No notebook directory")?)
        .args(["--edition", edition, "--emit", "stdout"])
        .stdin(Stdio::from(
            fs::File::open(input).map_err(|e| e.to_string())?,
        ))
        .output()
        .map_err(|e| {
            format!("Cannot start rustfmt: {e}. Install it with rustup component add rustfmt.")
        })?;
    if !result.status.success() {
        return Err(format!(
            "rustfmt did not change the file:\n{}",
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    let text = String::from_utf8(result.stdout).map_err(|e| e.to_string())?;
    if fragment {
        if text.trim() == "fn __rnb_format() {}" {
            return Ok(String::new());
        }
        Ok(text
            .strip_prefix("fn __rnb_format() {\n")
            .and_then(|s| s.strip_suffix("}\n"))
            .ok_or("Formatter changed the cell wrapper unexpectedly.")?
            .to_string())
    } else if notes.is_empty() {
        Ok(text)
    } else {
        let mut output = String::new();
        let mut restored = 0;
        for line in text.split_inclusive('\n') {
            if let Some((_, body)) = notes.iter().find(|(token, _)| line.trim() == token) {
                output.push_str(body);
                output.push('\n');
                restored += 1;
            } else {
                output.push_str(line);
            }
        }
        if restored != notes.len() {
            return Err("rustfmt changed a Markdown placeholder; no source was saved.".into());
        }
        Ok(output)
    }
}

fn header(req: &Request, key: &str) -> Option<String> {
    let mut found = req
        .headers()
        .iter()
        .filter(|h| h.field.as_str().as_str().eq_ignore_ascii_case(key));
    let value = found.next()?.value.as_str().to_owned();
    if found.next().is_some() {
        None
    } else {
        Some(value)
    }
}
fn respond(req: Request, status: u16, mime: &str, payload: String) {
    let mut response = Response::from_string(payload).with_status_code(StatusCode(status));
    for (k,v) in [("Content-Type",mime),("Cache-Control","no-store"),("X-Content-Type-Options","nosniff"),("Referrer-Policy","no-referrer"),
        ("Content-Security-Policy","default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")]{
        response.add_header(Header::from_bytes(k.as_bytes(),v.as_bytes()).expect("static header"));
    }
    let _ = req.respond(response);
}
fn failure(req: Request, code: u16, error: &str) {
    respond(
        req,
        code,
        "application/json; charset=utf-8",
        json!({"ok":false,"error":error}).to_string(),
    );
}

pub fn serve(args: Vec<OsString>) -> Result<()> {
    let mut temp_state = None;
    let mut text_edit = true;
    let mut port = 8765;
    let mut paths = vec![];
    let mut kernels = vec![];
    let mut extension_dirs = vec![];
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let data = || format!("Expected value after {}", arg.to_string_lossy());
        match arg.to_str().unwrap_or("") {
            "-h" | "--help" => {
                println!("Usage: workbench-lab lab [FOLDER_OR_NOTEBOOK] [--root PATH] [--notebook FILE.rs] [--kernel Cargo.toml] [--state-dir PATH] [--port PORT] [--extensions-dir PATH] [--read-only-text]");
                return Ok(());
            }
            "--extensions-dir" => extension_dirs.push(PathBuf::from(args.next().ok_or_else(data)?)),
            "--text-edit" => text_edit = true,
            "--read-only-text" => text_edit = false,
            "--state-dir" => temp_state = Some(PathBuf::from(args.next().ok_or_else(data)?)),
            "--port" => {
                port = args
                    .next()
                    .ok_or_else(data)?
                    .to_string_lossy()
                    .parse::<u16>()
                    .map_err(|_| "Invalid port")?
            }
            "--root" | "--notebook" => paths.push(PathBuf::from(args.next().ok_or_else(data)?)),
            "--kernel" => kernels.push(PathBuf::from(args.next().ok_or_else(data)?)),
            x if x.starts_with('-') => return Err(format!("Unknown option: {x}")),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    let state = temp_state
        .or_else(|| std::env::var_os("RNB_HOME").map(PathBuf::from))
        .or_else(|| {
            std::env::var_os("XDG_CONFIG_HOME").map(|p| PathBuf::from(p).join("workbench-lab"))
        })
        .or_else(|| {
            std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config/workbench-lab"))
        })
        .ok_or("Specify --state-dir for the local registry and theme.")?;
    let mut lab = Lab::new(state, text_edit, &extension_dirs)?;
    for p in paths {
        lab.registry.mount(
            p.canonicalize()
                .map_err(|e| format!("{}: {e}", p.display()))?,
        )?;
    }
    for p in kernels {
        lab.registry.kernel(
            p.canonicalize()
                .map_err(|e| format!("{}: {e}", p.display()))?,
        )?;
    }
    lab.persist()?;
    let server =
        Server::http(("127.0.0.1", port)).map_err(|e| format!("Starting local server: {e}"))?;
    let host = server
        .server_addr()
        .to_ip()
        .ok_or("No loopback address")?
        .to_string();
    let origin = format!("http://{host}");
    let token = entropy()?;
    println!("Open {origin} · Workbench Lab. Only run notebooks and kernels you trust.");
    // Let sessions release private worker directories on ordinary shutdown.
    let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let signal = stopping.clone();
    ctrlc::set_handler(move || signal.store(true, std::sync::atomic::Ordering::SeqCst))
        .map_err(|e| format!("Could not install the local shutdown handler: {e}"))?;
    while !stopping.load(std::sync::atomic::Ordering::SeqCst) {
        let Some(mut req) = server
            .recv_timeout(std::time::Duration::from_millis(200))
            .map_err(|e| format!("Local server: {e}"))?
        else {
            continue;
        };
        if header(&req, "Host").as_deref() != Some(&host) {
            failure(
                req,
                403,
                "Use the exact loopback address shown in the terminal.",
            );
            continue;
        }
        if req.method() == &Method::Get {
            let path = req.url().split('?').next().unwrap_or("");
            match path {
                "/" => respond(
                    req,
                    200,
                    "text/html; charset=utf-8",
                    include_str!("../../lab_static/index.html")
                        .replace("{{TOKEN}}", &token)
                        .replace("{{VERSION}}", env!("CARGO_PKG_VERSION")),
                ),
                "/lab.js" => respond(
                    req,
                    200,
                    "text/javascript; charset=utf-8",
                    include_str!("../../lab_static/lab.js").into(),
                ),
                "/editor.mjs" => respond(
                    req,
                    200,
                    "text/javascript; charset=utf-8",
                    include_str!("../../lab_static/editor.mjs").into(),
                ),
                "/render.mjs" => respond(
                    req,
                    200,
                    "text/javascript; charset=utf-8",
                    include_str!("../../lab_static/render.mjs").into(),
                ),
                "/menus.mjs" => respond(
                    req,
                    200,
                    "text/javascript; charset=utf-8",
                    include_str!("../../lab_static/menus.mjs").into(),
                ),
                "/lab.css" => respond(
                    req,
                    200,
                    "text/css; charset=utf-8",
                    include_str!("../../lab_static/lab.css").into(),
                ),
                "/theme.css" => {
                    respond(req, 200, "text/css; charset=utf-8", theme::css(&lab.theme))
                }
                _ => failure(req, 404, "File not found."),
            }
            continue;
        }
        if req.method() != &Method::Post
            || req.url() != "/api"
            || header(&req, "Origin").as_deref() != Some(&origin)
            || header(&req, "X-Rnb-Token").as_deref() != Some(&token)
            || header(&req, "Content-Type").as_deref() != Some("application/json")
        {
            failure(req, 403, "Open Workbench Lab from its local address.");
            continue;
        }
        if req.body_length().is_none_or(|n| n > LIMIT || n == 0) {
            failure(req, 400, "Invalid request size.");
            continue;
        }
        let mut body = Vec::new();
        use std::io::Read;
        if req
            .as_reader()
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut body)
            .is_err()
            || body.len() > LIMIT
        {
            failure(req, 400, "Could not read the request body.");
            continue;
        }
        match serde_json::from_slice(&body)
            .map_err(|_| "Invalid JSON.".into())
            .and_then(|v| lab.request(v))
        {
            Ok(state) => respond(
                req,
                200,
                "application/json; charset=utf-8",
                state.to_string(),
            ),
            Err(error) => failure(req, 400, &error),
        }
    }
    Ok(())
}
