use super::paths::{atomic, hash, Result};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

struct Edit {
    path: PathBuf,
    prior: Vec<u8>,
    after: String,
    label: String,
}

#[derive(Default)]
pub struct History {
    edits: VecDeque<Edit>,
    bytes: usize,
}

impl History {
    pub fn label(&self, path: &Path) -> Option<&str> {
        self.edits
            .iter()
            .rev()
            .find(|e| e.path == path)
            .map(|e| e.label.as_str())
    }
    pub fn record(&mut self, path: &Path, prior: &[u8], after: &[u8], label: &str) {
        if prior == after {
            return;
        }
        self.bytes += prior.len();
        self.edits.push_back(Edit {
            path: path.to_owned(),
            prior: prior.to_vec(),
            after: hash(after),
            label: label.to_owned(),
        });
        while self.bytes > 24 * 1024 * 1024 || self.edits.len() > 64 {
            let Some(old) = self.edits.pop_front() else {
                break;
            };
            self.bytes -= old.prior.len();
        }
    }
    pub fn undo(&mut self, path: &Path, current: &[u8]) -> Result<String> {
        let i = self
            .edits
            .iter()
            .rposition(|e| e.path == path)
            .ok_or("No saved edit to undo.")?;
        let item = &self.edits[i];
        if item.after != hash(current) {
            return Err("File was edited outside Lab since the last saved action. Undo will not overwrite it.".into());
        }
        atomic(path, &item.prior, Some(current))?;
        let edit = self.edits.remove(i).unwrap();
        self.bytes -= edit.prior.len();
        String::from_utf8(edit.prior).map_err(|_| "Prior text could not be restored.".into())
    }
    pub fn clear(&mut self, path: &Path) {
        self.edits.retain(|e| e.path != path);
        self.bytes = self.edits.iter().map(|e| e.prior.len()).sum();
    }
}

/// Stable in-session identities keep a cell's edits attached when its position
/// changes. No identifier is written to the user's Rust file.
#[derive(Default)]
pub struct CellHistory {
    next_id: u64,
    layouts: VecDeque<(PathBuf, String, Vec<u64>)>,
    edits: VecDeque<CellEdit>,
    bytes: usize,
}

struct CellEdit {
    id: u64,
    before: String,
    after: String,
}

impl CellHistory {
    fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
    pub fn layout(&mut self, path: &Path, revision: &str, count: usize) -> Vec<u64> {
        if let Some(entry) = self
            .layouts
            .iter()
            .rev()
            .find(|(p, r, ids)| p == path && r == revision && ids.len() == count)
        {
            return entry.2.clone();
        }
        let ids = (0..count).map(|_| self.id()).collect::<Vec<_>>();
        self.store(path, revision, &ids);
        ids
    }
    pub fn store(&mut self, path: &Path, revision: &str, ids: &[u64]) {
        self.layouts.retain(|(p, r, _)| p != path || r != revision);
        self.layouts
            .push_back((path.to_owned(), revision.to_owned(), ids.to_vec()));
        if self.layouts.len() > 160 {
            self.layouts.pop_front();
        }
    }
    pub fn transition(
        &mut self,
        mut ids: Vec<u64>,
        count: usize,
        action: &str,
        position: Option<usize>,
        above: bool,
        up: bool,
    ) -> Option<Vec<u64>> {
        match (action, position) {
            ("add_cell", _) if count == ids.len() + 1 => {
                let i = position.map_or(ids.len(), |i| i + usize::from(!above));
                ids.insert(i.min(ids.len()), self.id());
            }
            ("delete_cell", Some(i)) if count + 1 == ids.len() && i < ids.len() => {
                ids.remove(i);
            }
            ("move_cell", Some(i)) if count == ids.len() && i < ids.len() => {
                let to = if up {
                    i.checked_sub(1)
                } else {
                    i.checked_add(1)
                }?;
                if to >= count {
                    return None;
                }
                ids.swap(i, to);
            }
            ("save_cell" | "save_markdown" | "undo_cell", _) if count == ids.len() => {}
            _ => return None,
        }
        Some(ids)
    }
    pub fn record(&mut self, id: u64, before: &str, after: &str) {
        if before == after {
            return;
        }
        self.bytes += before.len();
        self.edits.push_back(CellEdit {
            id,
            before: before.to_owned(),
            after: hash(after.as_bytes()),
        });
        while self.bytes > 12 * 1024 * 1024 || self.edits.len() > 192 {
            let Some(old) = self.edits.pop_front() else {
                break;
            };
            self.bytes -= old.before.len();
        }
    }
    pub fn available(&self, id: u64, current: &str) -> bool {
        self.find(id, current).is_some()
    }
    fn find(&self, id: u64, current: &str) -> Option<usize> {
        let revision = hash(current.as_bytes());
        self.edits
            .iter()
            .rposition(|e| e.id == id && e.after == revision)
    }
    pub fn prior(&self, id: u64, current: &str) -> Option<(usize, &str)> {
        let index = self.find(id, current)?;
        Some((index, &self.edits[index].before))
    }
    pub fn consume(&mut self, index: usize) {
        if let Some(e) = self.edits.remove(index) {
            self.bytes -= e.before.len();
        }
    }
    pub fn clear(&mut self, path: &Path) {
        self.layouts.retain(|(p, _, _)| p != path);
        // Edits use unique IDs and are bounded; no deleted ID can be reused.
    }
}
