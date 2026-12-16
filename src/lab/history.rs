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
