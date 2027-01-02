use std::{
    iter,
    ops::Bound,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicUsize},
};

use bytes::Bytes;
use parking_lot::{Mutex, MutexGuard, RwLock};

use crate::{
    iterator::{fused::FusedIterator, merge::MergeIterator},
    mem_table::{MemTable, MemTableIterator},
};

pub type LsmStorageIterator = FusedIterator<MergeIterator<MemTableIterator>>;

#[derive(bon::Builder, Clone, Debug)]
pub struct BlobStorageConfig {
    mem_table_size: usize,
}

#[derive(Clone)]
pub struct BlobStorage {
    inner: Arc<LsmStorageInner>,
}

impl BlobStorage {
    pub fn new(path: impl AsRef<Path>, config: BlobStorageConfig) -> Self {
        let inner = Arc::new(LsmStorageInner::new(path, config));
        Self { inner }
    }

    pub fn get(&self, key: &[u8]) -> Option<Bytes> {
        self.inner.get(key)
    }

    pub fn set(&self, key: &[u8], value: &[u8]) {
        self.inner.set(key, value)
    }

    pub fn del(&self, key: &[u8]) {
        self.set(key, &[]);
    }

    pub fn scan(&self, lower: Bound<&[u8]>, upper: Bound<&[u8]>) -> LsmStorageIterator {
        self.inner.scan(lower, upper)
    }
}

#[derive(Clone)]
struct LsmStorageState {
    mem_table: Arc<MemTable>,
    imm_mem_tables: Vec<Arc<MemTable>>,
}

impl LsmStorageState {
    fn new() -> Self {
        Self {
            mem_table: Arc::new(MemTable::new(0)),
            imm_mem_tables: Vec::new(),
        }
    }
}

struct LsmStorageInner {
    state: Arc<RwLock<Arc<LsmStorageState>>>,
    state_lock: Mutex<()>,
    current_id: AtomicUsize,
    config: BlobStorageConfig,
    path: PathBuf,
}

impl LsmStorageInner {
    fn new(path: impl AsRef<Path>, config: BlobStorageConfig) -> Self {
        let state = Arc::new(RwLock::new(Arc::new(LsmStorageState::new())));
        Self {
            state,
            state_lock: Mutex::new(()),
            current_id: AtomicUsize::new(1),
            config,
            path: path.as_ref().to_path_buf(),
        }
    }

    fn get(&self, key: &[u8]) -> Option<Bytes> {
        let state = self.state.read().clone();
        if let Some(value) = iter::once(&state.mem_table)
            .chain(state.imm_mem_tables.iter())
            .find_map(|table| table.get(key))
        {
            if value.is_empty() {
                return None;
            }
            return Some(value);
        }

        None
    }

    fn set(&self, key: &[u8], value: &[u8]) {
        let should_freeze = {
            let state = self.state.read();
            state.mem_table.set(key, value);
            state.mem_table.aprox_size() >= self.config.mem_table_size
        };

        if should_freeze {
            let state_guard = self.state_lock.lock();
            if self.state.read().clone().mem_table.aprox_size() >= self.config.mem_table_size {
                self.freeze_memtable(state_guard);
            }
        }
    }

    fn scan(&self, lower: Bound<&[u8]>, upper: Bound<&[u8]>) -> LsmStorageIterator {
        let state = self.state.read().clone();
        let mut mem_table_iters = Vec::with_capacity(state.imm_mem_tables.len() + 1);
        mem_table_iters.push(Box::new(state.mem_table.scan(lower, upper)));
        state
            .imm_mem_tables
            .iter()
            .for_each(|table| mem_table_iters.push(Box::new(table.scan(lower, upper))));

        let mem_table_merge_iter = MergeIterator::new(mem_table_iters);

        FusedIterator::new(mem_table_merge_iter)
    }

    fn freeze_memtable(&self, _state_guard: MutexGuard<'_, ()>) {
        let new_table = Arc::new(MemTable::new(self.get_next_id()));

        let mut state = self.state.write();
        let mut snapshot = state.as_ref().clone();
        let frozen_table = std::mem::replace(&mut snapshot.mem_table, new_table);
        snapshot.imm_mem_tables.insert(0, frozen_table);
        *state = Arc::new(snapshot);
    }

    fn get_next_id(&self) -> usize {
        self.current_id
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::iterator::Iterator;
    use tempfile::tempdir;

    fn create_storage() -> (tempfile::TempDir, BlobStorage) {
        let dir = tempdir().unwrap();
        let storage = BlobStorage::new(
            dir.path(),
            BlobStorageConfig::builder()
                .mem_table_size(usize::MAX)
                .build(),
        );
        (dir, storage)
    }

    fn freeze_memtable(storage: &BlobStorage) {
        let guard = storage.inner.state_lock.lock();
        storage.inner.freeze_memtable(guard);
    }

    #[test]
    fn get_set_and_del() {
        let (_dir, storage) = create_storage();

        assert!(storage.get(b"key-1").is_none());

        storage.set(b"key-1", b"value-1");
        assert_eq!(&storage.get(b"key-1").unwrap()[..], b"value-1");

        storage.set(b"key-1", b"value-2");
        assert_eq!(&storage.get(b"key-1").unwrap()[..], b"value-2");

        storage.del(b"key-1");
        assert!(storage.get(b"key-1").is_none());
    }

    #[test]
    fn scan_returns_entries_in_order() {
        let (_dir, storage) = create_storage();
        storage.set(b"key-2", b"value-2");
        storage.set(b"key-1", b"value-1");
        storage.set(b"key-3", b"value-3");

        let mut iter = storage.scan(Bound::Unbounded, Bound::Unbounded);
        let expected = [
            (b"key-1".as_slice(), b"value-1".as_slice()),
            (b"key-2".as_slice(), b"value-2".as_slice()),
            (b"key-3".as_slice(), b"value-3".as_slice()),
        ];

        for (key, value) in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key);
            assert_eq!(iter.value(), value);
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn freeze_memtable_rotates_and_preserves_data() {
        let (_dir, storage) = create_storage();

        storage.set(b"key-1", b"value-1");
        freeze_memtable(&storage);

        storage.set(b"key-3", b"value-3");
        freeze_memtable(&storage);

        storage.set(b"key-2", b"value-2");

        let state = storage.inner.state.read().clone();
        assert_eq!(state.imm_mem_tables.len(), 2);
        assert!(state.mem_table.get(b"key-1").is_none());
        assert!(state.mem_table.get(b"key-3").is_none());

        assert_eq!(&storage.get(b"key-1").unwrap()[..], b"value-1");
        assert_eq!(&storage.get(b"key-2").unwrap()[..], b"value-2");
        assert_eq!(&storage.get(b"key-3").unwrap()[..], b"value-3");

        let mut iter = storage.scan(Bound::Unbounded, Bound::Unbounded);
        let expected = [
            (b"key-1".as_slice(), b"value-1".as_slice()),
            (b"key-2".as_slice(), b"value-2".as_slice()),
            (b"key-3".as_slice(), b"value-3".as_slice()),
        ];

        for (key, value) in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key);
            assert_eq!(iter.value(), value);
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn newest_memtable_value_wins_after_freeze() {
        let (_dir, storage) = create_storage();

        storage.set(b"key-1", b"old-value");
        freeze_memtable(&storage);

        storage.set(b"key-1", b"new-value");
        assert_eq!(&storage.get(b"key-1").unwrap()[..], b"new-value");

        storage.del(b"key-1");
        assert!(storage.get(b"key-1").is_none());
    }

    #[test]
    fn scan_orders_keys_from_older_memtable_before_newer_memtable() {
        let (_dir, storage) = create_storage();

        storage.set(b"key-1", b"value-1");
        freeze_memtable(&storage);

        storage.set(b"key-2", b"value-2");

        let mut iter = storage.scan(Bound::Unbounded, Bound::Unbounded);
        let expected = [
            (b"key-1".as_slice(), b"value-1".as_slice()),
            (b"key-2".as_slice(), b"value-2".as_slice()),
        ];

        for (key, value) in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key);
            assert_eq!(iter.value(), value);
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn scan_orders_interleaved_keys_across_memtables() {
        let (_dir, storage) = create_storage();

        storage.set(b"key-1", b"value-1");
        storage.set(b"key-4", b"value-4");
        freeze_memtable(&storage);

        storage.set(b"key-2", b"value-2");
        storage.set(b"key-5", b"value-5");
        freeze_memtable(&storage);

        storage.set(b"key-3", b"value-3");
        storage.set(b"key-6", b"value-6");

        let mut iter = storage.scan(Bound::Unbounded, Bound::Unbounded);
        let expected = [
            (b"key-1".as_slice(), b"value-1".as_slice()),
            (b"key-2".as_slice(), b"value-2".as_slice()),
            (b"key-3".as_slice(), b"value-3".as_slice()),
            (b"key-4".as_slice(), b"value-4".as_slice()),
            (b"key-5".as_slice(), b"value-5".as_slice()),
            (b"key-6".as_slice(), b"value-6".as_slice()),
        ];

        for (key, value) in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key);
            assert_eq!(iter.value(), value);
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }
}
