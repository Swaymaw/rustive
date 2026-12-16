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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CellDirection {
    Undo,
    Redo,
}

impl CellDirection {
    fn opposite(self) -> Self {
        match self {
            Self::Undo => Self::Redo,
            Self::Redo => Self::Undo,
        }
    }
}

struct CellEdit {
    id: u64,
    direction: CellDirection,
    restore: String,
    expected: String,
}

// A structural append/move may add the line terminator needed before a
// standalone marker. Treat that single terminator as layout, not a new edit.
fn cell_revision(body: &str) -> String {
    let logical = body
        .strip_suffix("\r\n")
        .or_else(|| body.strip_suffix('\n'))
        .unwrap_or(body);
    hash(logical.as_bytes())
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
            ("save_cell" | "save_markdown" | "undo_cell" | "redo_cell", _)
                if count == ids.len() => {}
            _ => return None,
        }
        Some(ids)
    }
    pub fn record(&mut self, id: u64, before: &str, after: &str) {
        if before == after {
            return;
        }
        // Branching history belongs to this cell alone. Moving it or saving
        // another cell cannot remove its redo stack.
        self.edits.retain(|edit| {
            let discard = edit.id == id && edit.direction == CellDirection::Redo;
            if discard {
                self.bytes -= edit.restore.len();
            }
            !discard
        });
        self.push(CellEdit {
            id,
            direction: CellDirection::Undo,
            restore: before.to_owned(),
            expected: cell_revision(after),
        });
    }

    fn push(&mut self, edit: CellEdit) {
        self.bytes += edit.restore.len();
        self.edits.push_back(edit);
        while self.bytes > 12 * 1024 * 1024 || self.edits.len() > 192 {
            let Some(old) = self.edits.pop_front() else {
                break;
            };
            self.bytes -= old.restore.len();
        }
    }

    pub fn candidate(
        &self,
        id: u64,
        current: &str,
        direction: CellDirection,
    ) -> Option<(usize, &str)> {
        let index = self
            .edits
            .iter()
            .rposition(|edit| edit.id == id && edit.direction == direction)?;
        let edit = &self.edits[index];
        // Never jump over a mismatched stack tip to a similarly named/body
        // cell or to a different historical branch.
        (edit.expected == cell_revision(current)).then_some((index, edit.restore.as_str()))
    }

    pub fn complete(&mut self, index: usize, before: String, after: &str) {
        // The caller may only commit a history action after the guarded file
        // write has succeeded. Until then neither stack is touched.
        let edit = self
            .edits
            .remove(index)
            .expect("selected cell history entry");
        self.bytes -= edit.restore.len();
        self.push(CellEdit {
            id: edit.id,
            direction: edit.direction.opposite(),
            restore: before,
            expected: cell_revision(after),
        });
    }

    pub fn clear(&mut self, path: &Path) {
        self.layouts.retain(|(p, _, _)| p != path);
        // Edits use unique IDs and are bounded; no deleted ID can be reused.
    }
}
