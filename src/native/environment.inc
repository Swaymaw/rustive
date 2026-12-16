// Shared dynamic crate: all resident types and dependencies come from this
// exact compiler build, never from a second Cargo copy.
use std::{any::Any, collections::BTreeMap};

pub type Erased = Box<dyn Any>;

#[derive(Default)]
pub struct State {
    cells: BTreeMap<usize, Erased>,
}

impl State {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get<T: Any>(&self, key: usize) -> Option<&T> {
        self.cells.get(&key)?.downcast_ref()
    }

    pub fn take(&mut self, key: usize) -> Option<Erased> {
        self.cells.remove(&key)
    }

    pub fn put(&mut self, key: usize, value: Erased) {
        self.cells.insert(key, value);
    }
}
