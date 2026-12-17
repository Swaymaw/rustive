// Shared dynamic crate: all resident types and dependencies come from this
// exact compiler build, never from a second Cargo copy.
use std::{any::Any, collections::BTreeMap};

pub type Erased = Box<dyn Any>;

/// One slot per exported binding, keyed by (zero-based cell, binding name).
/// Values are owned here and retrieved only through checked downcasts.
#[derive(Default)]
pub struct State {
    slots: BTreeMap<(usize, String), Erased>,
}

impl State {
    pub fn new() -> Self {
        Self::default()
    }

    /// Confirm that a slot exists and holds a `T`, without moving it.
    pub fn check<T: Any>(&self, cell: usize, name: &str) -> Result<(), String> {
        match self.slots.get(&(cell, name.to_owned())) {
            None => Err(format!(
                "`{name}` from cell {} is missing or stale. Run cell {} first, or choose Run prerequisites and cell.",
                cell + 1,
                cell + 1
            )),
            Some(value) if !value.is::<T>() => Err(format!(
                "`{name}` from cell {} has an incompatible native type. If inline definitions changed, rerun cell {} to recreate it. Otherwise give the binding an explicit type (for example, 2usize).",
                cell + 1,
                cell + 1
            )),
            Some(_) => Ok(()),
        }
    }

    pub fn take<T: Any>(&mut self, cell: usize, name: &str) -> Option<T> {
        let value = self.slots.remove(&(cell, name.to_owned()))?;
        match value.downcast::<T>() {
            Ok(value) => Some(*value),
            Err(value) => {
                self.slots.insert((cell, name.to_owned()), value);
                None
            }
        }
    }

    pub fn put<T: Any>(&mut self, cell: usize, name: &str, value: T) {
        self.slots.insert((cell, name.to_owned()), Box::new(value));
    }

    /// Drop every value produced by `cell`.
    pub fn forget(&mut self, cell: usize) {
        self.slots.retain(|(owner, _), _| *owner != cell);
    }
}
