#[cfg(test)]
#[path = "lsm_test.rs"]
mod lsm_test;

use std::{
    ops::Bound,
    sync::{Arc, atomic::AtomicUsize},
};

use bon::Builder;
use bytes::Bytes;
use parking_lot::{Mutex, MutexGuard, RwLock};

use crate::{
    iterators::{lsm::LsmIterator, merge::MergeIterator},
    mem_table::MemTable,
};

#[derive(Builder)]
pub struct BlobLsmOptions {
    sst_size: usize,
}

pub struct BlobLsm {
    inner: Arc<BlobLsmInner>,
}

impl BlobLsm {
    pub fn open(options: BlobLsmOptions) -> Self {
        let inner = Arc::new(BlobLsmInner::open(options));
        Self { inner }
    }

    pub fn get(&self, key: &[u8]) -> Option<Bytes> {
        self.inner.get(key)
    }

    pub fn put(&self, key: &[u8], value: &[u8]) {
        self.inner.put(key, value);
    }

    pub fn delete(&self, key: &[u8]) {
        self.inner.delete(key);
    }

    pub fn scan(&self, lower: Bound<&[u8]>, higher: Bound<&[u8]>) -> LsmIterator {
        self.inner.scan(lower, higher)
    }
}

#[derive(Clone)]
struct BlobLsmStorage {
    /// The active memtable
    memtable: Arc<MemTable>,
    /// Rotated immutable memtables
    imm_memtable: Vec<Arc<MemTable>>,
}

impl BlobLsmStorage {
    fn create() -> Self {
        Self {
            memtable: Arc::new(MemTable::create(0)),
            imm_memtable: Vec::new(),
        }
    }
}

struct BlobLsmInner {
    options: BlobLsmOptions,
    storage: Arc<RwLock<Arc<BlobLsmStorage>>>,
    storage_lock: Mutex<()>,
    next_sst_id: AtomicUsize,
}

impl BlobLsmInner {
    fn open(options: BlobLsmOptions) -> Self {
        Self {
            options,
            storage: Arc::new(RwLock::new(Arc::new(BlobLsmStorage::create()))),
            storage_lock: Mutex::new(()),
            next_sst_id: AtomicUsize::new(1),
        }
    }

    fn get(&self, key: &[u8]) -> Option<Bytes> {
        let storage = self.storage.read().clone();
        std::iter::once(&storage.memtable)
            .chain(storage.imm_memtable.iter())
            .find_map(|memtable| memtable.get(key))
            .filter(|value| !value.is_empty())
    }

    fn put(&self, key: &[u8], value: &[u8]) {
        let needs_freeze = {
            let storage = self.storage.read().clone();
            storage.memtable.put(key, value);
            storage.memtable.aprox_size() >= self.options.sst_size
        };

        if needs_freeze {
            let lock = self.storage_lock.lock();
            let should_freeze =
                self.storage.read().clone().memtable.aprox_size() >= self.options.sst_size;
            if should_freeze {
                self.freeze_memtable(&lock);
            }
        }
    }

    fn delete(&self, key: &[u8]) {
        self.put(key, &[]);
    }

    fn scan(&self, lower: Bound<&[u8]>, higher: Bound<&[u8]>) -> LsmIterator {
        let storage = self.storage.read().clone();

        let mut iters = Vec::with_capacity(storage.imm_memtable.len() + 1);
        iters.push(Box::new(storage.memtable.scan(lower, higher)));
        storage
            .imm_memtable
            .iter()
            .for_each(|memtable| iters.push(Box::new(memtable.scan(lower, higher))));

        let merge_iterator = MergeIterator::create(iters);
        LsmIterator::create(merge_iterator)
    }

    fn next_sst_id(&self) -> usize {
        self.next_sst_id
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    }

    fn freeze_memtable(&self, _storage_lock: &MutexGuard<'_, ()>) {
        let new_memtable = Arc::new(MemTable::create(self.next_sst_id()));

        let mut storage = self.storage.write();
        let mut snapshot = storage.as_ref().clone();
        let old_memtable = std::mem::replace(&mut snapshot.memtable, new_memtable);
        snapshot.imm_memtable.insert(0, old_memtable);
        *storage = Arc::new(snapshot);
    }
}
