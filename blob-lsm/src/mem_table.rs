#[cfg(test)]
#[path = "mem_table_test.rs"]
mod mem_table_test;

use std::sync::{Arc, atomic::AtomicUsize};

use bytes::Bytes;
use crossbeam_skiplist::SkipMap;

pub struct MemTable {
    #[allow(dead_code)]
    pub id: usize,
    map: Arc<SkipMap<Bytes, Bytes>>,
    aprox_size: AtomicUsize,
}

impl MemTable {
    pub fn create(id: usize) -> Self {
        Self {
            id,
            map: Arc::new(SkipMap::new()),
            aprox_size: AtomicUsize::new(0),
        }
    }

    pub fn get(&self, key: &[u8]) -> Option<Bytes> {
        self.map.get(key).map(|item| item.value().clone())
    }

    pub fn put(&self, key: &[u8], value: &[u8]) {
        self.map
            .insert(Bytes::copy_from_slice(key), Bytes::copy_from_slice(value));
        self.aprox_size
            .fetch_add(key.len() + value.len(), std::sync::atomic::Ordering::SeqCst);
    }

    pub fn aprox_size(&self) -> usize {
        self.aprox_size.load(std::sync::atomic::Ordering::Relaxed)
    }
}
