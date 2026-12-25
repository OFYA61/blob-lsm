#[cfg(test)]
#[path = "mem_table_test.rs"]
mod mem_table_test;

use std::{
    ops::Bound,
    sync::{Arc, atomic::AtomicUsize},
};

use bytes::Bytes;
use crossbeam_skiplist::SkipMap;
use ouroboros::self_referencing;

use crate::iterators::{StorageIterator, map_bound};

pub(crate) struct MemTable {
    #[allow(dead_code)]
    pub id: usize,
    map: Arc<SkipMap<Bytes, Bytes>>,
    aprox_size: AtomicUsize,
}

impl MemTable {
    pub(crate) fn create(id: usize) -> Self {
        Self {
            id,
            map: Arc::new(SkipMap::new()),
            aprox_size: AtomicUsize::new(0),
        }
    }

    pub(crate) fn get(&self, key: &[u8]) -> Option<Bytes> {
        self.map.get(key).map(|item| item.value().clone())
    }

    pub(crate) fn put(&self, key: &[u8], value: &[u8]) {
        self.map
            .insert(Bytes::copy_from_slice(key), Bytes::copy_from_slice(value));
        self.aprox_size
            .fetch_add(key.len() + value.len(), std::sync::atomic::Ordering::SeqCst);
    }

    pub(crate) fn scan(&self, lower: Bound<&[u8]>, higher: Bound<&[u8]>) -> MemTableIterator {
        let mut iter = MemTableIteratorBuilder {
            memtable: self.map.clone(),
            iter_builder: |memtable| memtable.range((map_bound(lower), map_bound(higher))),
            current: None,
        }
        .build();
        iter.next();
        iter
    }

    pub(crate) fn aprox_size(&self) -> usize {
        self.aprox_size.load(std::sync::atomic::Ordering::Relaxed)
    }
}

type SkipMapRangeIter<'a> =
    crossbeam_skiplist::map::Range<'a, Bytes, (Bound<Bytes>, Bound<Bytes>), Bytes, Bytes>;

#[self_referencing]
pub(crate) struct MemTableIterator {
    memtable: Arc<SkipMap<Bytes, Bytes>>,
    #[borrows(memtable)]
    #[not_covariant]
    iter: SkipMapRangeIter<'this>,
    /// Store pointer copies to the current key-value
    current: Option<(Bytes, Bytes)>,
}

impl StorageIterator for MemTableIterator {
    fn key(&self) -> &[u8] {
        self.with_current(|current| {
            current
                .as_ref()
                .expect("called key on invalid MemTableIterator")
                .0
                .as_ref()
        })
    }

    fn value(&self) -> &[u8] {
        self.with_current(|current| {
            current
                .as_ref()
                .expect("called value on invalid MemTableIterator")
                .1
                .as_ref()
        })
    }

    fn next(&mut self) {
        let next = self.with_iter_mut(|iter| {
            iter.next()
                .map(|entry| (entry.key().clone(), entry.value().clone()))
        });
        self.with_current_mut(|current| *current = next);
    }

    fn is_valid(&self) -> bool {
        self.with_current(|current| current.is_some())
    }
}
