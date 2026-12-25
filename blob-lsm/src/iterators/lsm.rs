#[cfg(test)]
#[path = "lsm_test.rs"]
mod lsm_test;

use crate::{
    iterators::{StorageIterator, merge::MergeIterator},
    mem_table::MemTableIterator,
};

pub struct LsmIterator(MergeIterator<MemTableIterator>);

impl LsmIterator {
    pub(crate) fn create(merge_iterator: MergeIterator<MemTableIterator>) -> Self {
        let mut iter = Self(merge_iterator);
        iter.skip_tombsones();
        iter
    }

    fn skip_tombsones(&mut self) {
        while self.is_valid() && self.value().is_empty() {
            self.0.next();
        }
    }
}

impl StorageIterator for LsmIterator {
    fn key(&self) -> &[u8] {
        self.0.key()
    }

    fn value(&self) -> &[u8] {
        self.0.value()
    }

    fn next(&mut self) {
        self.0.next();
        self.skip_tombsones();
    }

    fn is_valid(&self) -> bool {
        self.0.is_valid()
    }
}
