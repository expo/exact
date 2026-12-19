//! Each kept occurrence's position, by identity. The index is persistent: a turn stages
//! the positions it leaves beside those that stand, copying only the paths it writes, and
//! installing them is a move.
use alloc::rc::Rc;
use core::ops::Index;
use exact_core::Ordered;

#[derive(Clone, Default)]
pub(super) struct PositionMap(Ordered<Rc<str>, usize>);

impl PositionMap {
    #[cfg(debug_assertions)]
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn get(&self, key: &str) -> Option<&usize> {
        self.0.get(key)
    }

    pub(super) fn insert(&mut self, key: impl Into<Rc<str>>, value: usize) {
        self.0.insert(key.into(), value);
    }

    pub(super) fn remove(&mut self, key: &str) {
        self.0.remove(key);
    }
}

impl<K: AsRef<str> + ?Sized> Index<&K> for PositionMap {
    type Output = usize;
    fn index(&self, key: &K) -> &usize {
        self.get(key.as_ref()).expect("indexed occurrence")
    }
}
