//! The browser Lab: registered paths, notebook editing, sessions and settings.
//! HTTP, access control and threading live in `server.rs`.
mod extensions;
mod files;
mod format;
mod history;
mod paths;
mod picker;
mod registry;
mod server;
mod theme;

use crate::{auto::Session, notebook::Notebook, notebook_edit, runner};
use history::CellDirection;
use paths::{abs, atomic, hash, name, read, read_text, Registry, Result, MAX_SOURCE};
use registry::Recipes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
};

const MAX_SESSIONS: usize = 10;
const MAX_CELLS: usize = 128;
const TEXT_LIMIT: usize = 128 * 1024;

/// Every browser request names one of these actions.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Start,
    Rescan,
    Tree,
    Picker,
    ScanKernels,
    Mount,
    RegisterKernel,
    Unmount,
    UnregisterKernel,
    Theme,
    SaveTheme,
    ExtensionSetup,
    ExtensionEnable,
    ExtensionPreview,
    ExtensionRun,
    CopyPath,
    TrashList,
    CreatePath,
    RenamePath,
    DeletePath,
    TrashPath,
    RestorePath,
    Open,
    Save,
    Run,
    RunAll,
    RunWithPrerequisites,
    Reset,
    Interrupt,
    Undo,
    AddCell,
    DeleteCell,
    MoveCell,
    SaveCell,
    SaveMarkdown,
    UndoCell,
    RedoCell,
    Format,
    FormatCell,
}

impl Action {
    fn name(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// Edits that must change exactly one cell body.
    fn edits_one_cell(self) -> bool {
        matches!(
            self,
            Self::SaveCell | Self::SaveMarkdown | Self::UndoCell | Self::RedoCell
        )
    }

    /// The session command sent after the source has been handled.
    fn session_command(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::RunAll => "run_all",
            Self::RunWithPrerequisites => "run_with_prerequisites",
            Self::Reset => "reset",
            _ => "state",
        }
    }

    fn history_label(self) -> &'static str {
        match self {
            Self::AddCell => "add cell",
            Self::DeleteCell => "delete cell",
            Self::MoveCell => "move cell",
            Self::SaveMarkdown => "Markdown edit",
            Self::Format => "format",
            Self::UndoCell => "cell undo",
            Self::RedoCell => "cell redo",
            _ => "source edit",
        }
    }
}

/// Reuse the Lab's Cargo projection for a one-off or interactive terminal session.
pub(crate) fn cli_cargo_recipe(path: &Path, manifest: &Path) -> Result<Value> {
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
    let (_, recipe) = Recipes::new().recipe(&kernel, path)?;
    Ok(recipe)
}

struct Runtime {
    generation: String,
    session: Session,
    previous: BTreeMap<u64, Value>,
    last: BTreeMap<u64, Value>,
}

/// One notebook session. Its runtime has its own lock so a long run holds
/// only this session; `cancel` is reachable without either lock.
struct Slot {
    runtime: Mutex<Runtime>,
    cancel: Arc<AtomicBool>,
}

type SessionKey = (PathBuf, String);

/// State shared by the request threads.
struct Shared {
    lab: Mutex<Lab>,
    /// Sessions currently compiling or running, by the browser's path.
    running: Mutex<Vec<(String, Arc<AtomicBool>)>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panicking request must not make the Lab permanently unusable.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Shared {
    fn lab(&self) -> MutexGuard<'_, Lab> {
        lock(&self.lab)
    }

    fn interrupt(&self, rel: &str) -> bool {
        let running = lock(&self.running);
        let mut any = false;
        for (_, cancel) in running.iter().filter(|(path, _)| path == rel) {
            cancel.store(true, Ordering::SeqCst);
            any = true;
        }
        any
    }

    fn interrupt_all(&self) {
        for (_, cancel) in lock(&self.running).iter() {
            cancel.store(true, Ordering::SeqCst);
        }
    }
}

/// Handle one API request. Notebook actions are prepared under the Lab lock,
/// then run with only their session locked.
fn api(shared: &Shared, v: Value) -> Result<Value> {
    let action: Action =
        serde_json::from_value(v["action"].clone()).map_err(|_| "Unknown Lab action.")?;
    if action == Action::Interrupt {
        let rel = v["path"].as_str().unwrap_or_default();
        return Ok(json!({"ok":true,"interrupted":shared.interrupt(rel)}));
    }
    let prepared = shared.lab().request(action, &v)?;
    match prepared {
        Prepared::Done(value) => Ok(value),
        Prepared::Extension(run) => extensions::Extensions::execute(run),
        Prepared::Session(dispatch) => {
            let rel = v["path"].as_str().unwrap_or_default().to_owned();
            let cancel = dispatch.slot.cancel.clone();
            lock(&shared.running).push((rel, cancel.clone()));
            let result = dispatch.finish();
            lock(&shared.running).retain(|(_, c)| !Arc::ptr_eq(c, &cancel));
            result
        }
    }
}

enum Prepared {
    Done(Value),
    Extension(extensions::Approved),
    Session(Dispatch),
}

/// A notebook action whose source work is done; the session step remains.
struct Dispatch {
    slot: Arc<Slot>,
    command: Value,
    file: PathBuf,
    revision: String,
    reset: bool,
    cell_features: Option<Vec<(u64, bool, bool)>>,
    describe: Value,
}

impl Dispatch {
    fn finish(self) -> Result<Value> {
        let mut runtime = lock(&self.slot.runtime);
        // One Interrupt stops the whole request, including later cells of Run all.
        self.slot.cancel.store(false, Ordering::SeqCst);
        let mut state = runtime.session.dispatch(self.command);
        if hash(&read(&self.file, MAX_SOURCE)?) != self.revision {
            return Err("Source changed during this action. Reopen it.".into());
        }
        if self.reset {
            runtime.previous.clear();
        }
        if let Some(cells) = state["cells"].as_array_mut() {
            for c in cells.iter_mut() {
                let index = c["number"]
                    .as_u64()
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|n| usize::try_from(n).ok());
                if let Some(&(id, undo, redo)) =
                    index.and_then(|i| self.cell_features.as_ref()?.get(i))
                {
                    c["id"] = json!(id);
                    c["undo"] = json!(undo);
                    c["redo"] = json!(redo);
                }
                if !c["cached"].as_bool().unwrap_or_default() && c["last"].is_null() {
                    if let Some(old) = c["number"]
                        .as_u64()
                        .and_then(|i| runtime.previous.get(&i))
                        .filter(|x| x["label"] == c["label"] && x["id"] == c["id"])
                    {
                        c["last"] = old["last"].clone();
                        c["stale"] = json!(!c["last"].is_null());
                    }
                }
            }
            runtime.last = cells
                .iter()
                .filter_map(|c| c["number"].as_u64().map(|n| (n, c.clone())))
                .collect();
        }
        state["generation"] = json!(runtime.generation);
        merge(&mut state, self.describe);
        Ok(state)
    }
}

fn merge(state: &mut Value, extra: Value) {
    if let (Some(state), Value::Object(extra)) = (state.as_object_mut(), extra) {
        state.extend(extra);
    }
}

struct Lab {
    registry: Registry,
    recipes: Recipes,
    state: PathBuf,
    sessions: BTreeMap<SessionKey, Arc<Slot>>,
    order: VecDeque<SessionKey>,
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

/// Keep a file's CRLF convention when it consistently uses CRLF.
fn keep_line_endings(before: &[u8], text: String) -> String {
    let before = String::from_utf8_lossy(before);
    if before.contains("\r\n") && !before.replace("\r\n", "").contains('\n') {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text
    }
}

impl Lab {
    fn new(state: PathBuf, text_edit: bool, extension_dirs: &[PathBuf]) -> Result<Self> {
        std::fs::create_dir_all(&state).map_err(|e| e.to_string())?;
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

    fn forget_sessions(&mut self, keep: impl Fn(&SessionKey) -> bool) {
        self.sessions.retain(|key, _| keep(key));
        self.order.retain(|key| keep(key));
    }

    fn session(&mut self, path: &Path, key: &str) -> Result<Arc<Slot>> {
        let (generation, cfg) = if key == "std" {
            (key.into(), None)
        } else {
            let kernel = self
                .registry
                .kernels
                .iter()
                .find(|k| k.id == key)
                .ok_or("Register or select a Cargo kernel.")?;
            let (gen, cfg) = self.recipes.recipe(kernel, path)?;
            (gen, Some(cfg))
        };
        let id = (path.to_owned(), key.to_owned());
        self.order.retain(|v| *v != id);
        self.order.push_back(id.clone());
        let stale = self.sessions.get(&id).is_none_or(|slot| {
            // A busy session keeps its generation until it is free again.
            slot.runtime
                .try_lock()
                .is_ok_and(|rt| rt.generation != generation)
        });
        if stale {
            let previous = self
                .sessions
                .remove(&id)
                .and_then(|slot| slot.runtime.try_lock().ok().map(|rt| rt.last.clone()))
                .unwrap_or_default();
            let session = Session::new(path, cfg.as_ref())?;
            let cancel = session.cancel_handle();
            self.sessions.insert(
                id.clone(),
                Arc::new(Slot {
                    runtime: Mutex::new(Runtime {
                        generation,
                        session,
                        previous,
                        last: BTreeMap::new(),
                    }),
                    cancel,
                }),
            );
        }
        while self.order.len() > MAX_SESSIONS {
            if let Some(old) = self.order.pop_front() {
                self.sessions.remove(&old);
            }
        }
        self.sessions
            .get(&id)
            .cloned()
            .ok_or_else(|| "Session was not created.".into())
    }

    fn request(&mut self, action: Action, v: &Value) -> Result<Prepared> {
        use Action as A;
        let rel = v["path"].as_str().unwrap_or("").to_owned();
        let done = |value: Value| Ok(Prepared::Done(value));
        match action {
            A::Start | A::Rescan => {
                let mut list = self.listing(&rel)?;
                list["discovered"] = picker::discover(&self.registry);
                return done(list);
            }
            A::Tree => return done(self.listing(&rel)?),
            A::Picker => return done(picker::browse(v)?),
            A::ScanKernels => return done(picker::discover(&self.registry)),
            A::Mount | A::RegisterKernel => {
                let p = abs(&flag(v, "absolute")?)?;
                let id = if action == A::Mount {
                    self.update_registry(|r| r.mount(p))?
                } else {
                    self.update_registry(|r| r.kernel(p))?
                };
                let mut state = self.listing("")?;
                state["id"] = json!(id);
                state["discovered"] = picker::discover(&self.registry);
                return done(state);
            }
            A::Unmount | A::UnregisterKernel => {
                let id = flag(v, "id")?;
                self.update_registry(|r| {
                    if action == A::Unmount {
                        r.mounts.retain(|m| m.id != id);
                    } else {
                        r.kernels.retain(|k| k.id != id);
                    }
                    Ok(id.clone())
                })?;
                // Free references and compiled workers when access is removed.
                if action == A::UnregisterKernel {
                    self.forget_sessions(|(_, kernel)| kernel != &id);
                } else {
                    self.forget_sessions(|_| false);
                }
                return done(self.listing("")?);
            }
            A::Theme => {
                return done(
                    json!({"ok":true,"theme":self.theme,"defaults":theme::defaults(),"extensions":self.extensions.list(&self.theme)}),
                )
            }
            A::SaveTheme => {
                self.theme = theme::store(&self.state.join("theme.json"), v["theme"].clone())?;
                self.extensions.revoke();
                return done(
                    json!({"ok":true,"theme":self.theme,"extensions":self.extensions.list(&self.theme)}),
                );
            }
            A::ExtensionSetup => return done(self.extensions.setup(v, &self.theme)?),
            A::ExtensionEnable => {
                let id = flag(v, "id")?;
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
                return done(
                    json!({"ok":true,"theme":self.theme,"extensions":self.extensions.list(&self.theme)}),
                );
            }
            A::ExtensionPreview => return done(self.extensions.preview(v, &self.theme)?),
            // The provider call itself runs after the Lab lock is released.
            A::ExtensionRun => {
                return Ok(Prepared::Extension(
                    self.extensions.approve(v, &self.theme)?,
                ))
            }
            A::CopyPath => {
                let real = self.registry.resolve(&rel)?;
                return done(json!({"ok":true,"absolute":real}));
            }
            A::TrashList => {
                return done(json!({"ok":true,"entries":files::trash_list(&self.registry)}))
            }
            A::CreatePath | A::RenamePath | A::DeletePath | A::TrashPath | A::RestorePath => {
                let moves = matches!(action, A::RenamePath | A::DeletePath | A::TrashPath);
                let old = moves.then(|| self.registry.resolve(&rel).ok()).flatten();
                let answer = files::action(&self.registry, v)?;
                if let Some(path) = old {
                    self.history.clear(&path);
                    self.cell_history.clear(&path);
                }
                if moves {
                    self.forget_sessions(|(file, _)| file.exists());
                }
                return done(answer);
            }
            A::Interrupt => return Err("Interrupt is handled without the Lab lock.".into()),
            A::Open
            | A::Save
            | A::Run
            | A::RunAll
            | A::RunWithPrerequisites
            | A::Reset
            | A::Undo
            | A::AddCell
            | A::DeleteCell
            | A::MoveCell
            | A::SaveCell
            | A::SaveMarkdown
            | A::UndoCell
            | A::RedoCell
            | A::Format
            | A::FormatCell => {}
        }
        let file = self.registry.resolve(&rel)?;
        if file.extension().and_then(|s| s.to_str()) != Some("rs") {
            return done(self.text_file(action, v, &rel, &file)?);
        }
        self.notebook(action, v, rel, file)
    }

    /// Open, save or undo a non-Rust text file.
    fn text_file(&mut self, action: Action, v: &Value, rel: &str, file: &Path) -> Result<Value> {
        let editable = self.text_edit;
        let writes = matches!(action, Action::Save | Action::Undo);
        if writes && !editable {
            return Err("Text editing is disabled in this Lab session.".into());
        }
        if !matches!(action, Action::Open | Action::Save | Action::Undo) {
            return Err("Only Rust notebooks can run or be formatted.".into());
        }
        let data = read(file, TEXT_LIMIT)?;
        let mut revision = hash(&data);
        let mut preview =
            String::from_utf8(data.clone()).map_err(|_| "Lab only previews UTF-8 text.")?;
        if preview.contains('\0') {
            return Err("Lab only previews text files.".into());
        }
        if writes {
            if v["revision"].as_str() != Some(&revision) {
                return Err("Source changed on disk. Reopen it before saving.".into());
            }
            if action == Action::Undo {
                preview = self.history.undo(file, &data)?;
            } else {
                preview = flag(v, "source")?;
                if preview.len() > TEXT_LIMIT || preview.contains('\0') {
                    return Err("Text exceeds 128 KiB or contains a NUL byte.".into());
                }
                preview = keep_line_endings(&data, preview);
                atomic(file, preview.as_bytes(), Some(&data))?;
                self.history
                    .record(file, &data, preview.as_bytes(), "text edit");
            }
            revision = hash(preview.as_bytes());
        }
        Ok(
            json!({"ok":true,"path":rel,"name":name(file),"preview":preview,"source":preview,
            "editable":editable,"undo":self.history.label(file),"revision":revision,"markdown":file.extension().and_then(|s|s.to_str())==Some("md")}),
        )
    }

    /// Apply a source change to a Rust notebook, then hand the session step
    /// back to the caller to run outside the Lab lock.
    fn notebook(
        &mut self,
        action: Action,
        v: &Value,
        rel: String,
        file: PathBuf,
    ) -> Result<Prepared> {
        let key = v["kernel"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| self.registry.default_kernel(&file));
        // Normalize links/state sent by v0.10.1 without creating a second worker.
        let key = key.strip_prefix("native:").unwrap_or(&key).to_owned();
        let kernel = self.registry.kernels.iter().find(|k| k.id == key).cloned();
        if key != "std" && kernel.is_none() {
            return Err("The Cargo kernel is not registered.".into());
        }
        let kernel_name = kernel
            .as_ref()
            .map_or("Standalone Rust".into(), |k| k.title.clone());
        let before = read(&file, MAX_SOURCE)?;
        let mut revision = hash(&before);
        if action != Action::Open && v["revision"].as_str() != Some(&revision) {
            return Err("Source changed on disk. Reopen the file before saving or running.".into());
        }
        let mut source =
            String::from_utf8(before.clone()).map_err(|_| "Rust source must be UTF-8.")?;
        if action == Action::FormatCell || (action == Action::Format && v["preview"] == true) {
            let draft = flag(v, "source")?;
            let edition = self.edition(kernel, &file)?;
            let formatted = format::rustfmt(&file, &draft, &edition, action == Action::FormatCell)?;
            return Ok(Prepared::Done(json!({"ok":true,"formatted":formatted})));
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
        let mut replayed = None;
        let mut write = false;
        match action {
            Action::Save => {
                source = flag(v, "source")?;
                write = true;
            }
            Action::SaveCell => {
                let cell = selected.ok_or("Cell does not exist.")?;
                let start = cell.body_start(&source);
                let mut replacement = flag(v, "source")?;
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
            Action::UndoCell | Action::RedoCell => {
                let cell = selected.ok_or("Cell does not exist.")?;
                let direction = if action == Action::UndoCell {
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
                let not_last = prior_layout
                    .as_ref()
                    .and_then(|layout| layout.cells.last())
                    .is_some_and(|last| last.start != cell.start);
                if !replacement.is_empty() && !replacement.ends_with('\n') && not_last {
                    source.replace_range(span, &format!("{replacement}\n"));
                } else {
                    source.replace_range(span, replacement);
                }
                write = true;
            }
            Action::AddCell | Action::DeleteCell | Action::MoveCell | Action::SaveMarkdown => {
                source = notebook_edit::apply(&source, &action.name(), v)?;
                write = true;
            }
            Action::Undo => {
                source = self.history.undo(&file, &before)?;
                revision = hash(source.as_bytes());
            }
            Action::Format => {
                let edition = self.edition(kernel, &file)?;
                source = format::rustfmt(&file, &source, &edition, false)?;
                write = true;
            }
            _ => {}
        }
        if write {
            source = keep_line_endings(&before, source);
            if source.len() > MAX_SOURCE {
                return Err("Notebook exceeds 1 MiB.".into());
            }
            let next_layout = Notebook::parse(source.clone()).ok();
            if next_layout
                .as_ref()
                .is_some_and(|n| n.cells.len() > MAX_CELLS)
            {
                return Err(format!("At most {MAX_CELLS} cells are supported."));
            }
            let structure =
                "Keep cell delimiters intact; use Edit source to change notebook structure.";
            let localized_body = if action.edits_one_cell() {
                let prior = std::str::from_utf8(&before).map_err(|e| e.to_string())?;
                let selected = selected.ok_or("Cell does not exist.")?;
                let next = next_layout
                    .as_ref()
                    .and_then(|n| n.cells.get(position?))
                    .ok_or(structure)?;
                if prior[..selected.start] != source[..next.start]
                    || prior[selected.end..] != source[next.end..]
                    || prior_layout.as_ref().map(|l| l.cells.len())
                        != next_layout.as_ref().map(|l| l.cells.len())
                {
                    return Err(structure.into());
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
            self.history
                .record(&file, &before, source.as_bytes(), action.history_label());
            revision = hash(source.as_bytes());
            if let (Some(ids), Some(next)) = (prior_ids, next_layout) {
                if let Some(ids) = self.cell_history.transition(
                    ids,
                    next.cells.len(),
                    &action.name(),
                    position,
                    v["where"] == "above",
                    v["direction"] == "up",
                ) {
                    if matches!(action, Action::SaveCell | Action::SaveMarkdown) {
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
        let cell_features = Notebook::parse(source.clone()).ok().map(|layout| {
            self.cell_history
                .layout(&file, &revision, layout.cells.len())
                .into_iter()
                .zip(&layout.cells)
                .map(|(id, slot)| {
                    let current = &source[slot.body_start(&source)..slot.end];
                    let can = |direction| {
                        self.cell_history
                            .candidate(id, current, direction)
                            .is_some()
                    };
                    (id, can(CellDirection::Undo), can(CellDirection::Redo))
                })
                .collect::<Vec<_>>()
        });
        let describe = json!({
            "undo": self.history.label(&file),
            "kernel": key,
            "kernel_name": kernel_name,
            "path": rel,
            "name": name(&file),
            "source": source,
            "revision": revision,
        });
        let slot = match self.session(&file, &key) {
            Ok(slot) => slot,
            Err(error) => {
                let mut state = json!({"ok":false,"error":error,"cells":[]});
                merge(&mut state, describe);
                return Ok(Prepared::Done(state));
            }
        };
        Ok(Prepared::Session(Dispatch {
            slot,
            command: json!({"action":action.session_command(),"cell":v["cell"],"expected_source":source}),
            file,
            revision,
            reset: action == Action::Reset,
            cell_features,
            describe,
        }))
    }

    fn edition(&mut self, k: Option<paths::Kernel>, notebook: &Path) -> Result<String> {
        if let Some(k) = k {
            let (_, config) = self.recipes.recipe(&k, notebook)?;
            flag(&config, "edition")
        } else {
            Ok("2021".into())
        }
    }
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
                println!("Usage: workbench-lab lab [FOLDER_OR_NOTEBOOK] [--root PATH] [--notebook FILE.rs] [--kernel Cargo.toml] [--state-dir PATH] [--port PORT] [--extensions-dir PATH] [--read-only-text]\n\nEnvironment: WORKBENCH_CACHE_DIR (compiled dependency cache), WORKBENCH_CELL_TIMEOUT (seconds per cell run; default unlimited, use Interrupt).");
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
    runner::Scratch::sweep_stale();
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
    server::run(lab, port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_round_trips_its_wire_name() {
        for name in [
            "run_with_prerequisites",
            "save_markdown",
            "extension_run",
            "interrupt",
        ] {
            let action: Action = serde_json::from_value(json!(name)).unwrap();
            assert_eq!(action.name(), name);
        }
        assert!(serde_json::from_value::<Action>(json!("rm_rf")).is_err());
    }

    #[test]
    fn crlf_files_keep_crlf() {
        assert_eq!(
            keep_line_endings(b"a\r\nb\r\n", "a\nc\n".into()),
            "a\r\nc\r\n"
        );
        assert_eq!(keep_line_endings(b"a\nb\r\n", "a\nc\n".into()), "a\nc\n");
    }
}
