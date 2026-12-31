use std::{
    ops::Bound,
    sync::{Arc, atomic::AtomicUsize},
};

use anyhow::Result;
use bytes::Bytes;
use crossbeam_skiplist::SkipMap;
use ouroboros::self_referencing;

use crate::iterator::Iterator;

fn map_bound(bound: Bound<&[u8]>) -> Bound<Bytes> {
    match bound {
        Bound::Included(val) => Bound::Included(Bytes::copy_from_slice(val)),
        Bound::Excluded(val) => Bound::Excluded(Bytes::copy_from_slice(val)),
        Bound::Unbounded => Bound::Unbounded,
    }
}

pub(crate) struct MemTable {
    id: usize,
    map: Arc<SkipMap<Bytes, Bytes>>,
    aprox_size: AtomicUsize,
}

impl MemTable {
    pub fn new(id: usize) -> Self {
        Self {
            id,
            map: Arc::new(SkipMap::new()),
            aprox_size: AtomicUsize::new(0),
        }
    }

    pub fn get(&self, key: &[u8]) -> Option<Bytes> {
        self.map.get(key).map(|entry| entry.value().clone())
    }

    pub fn set(&self, key: &[u8], value: &[u8]) {
        self.map
            .insert(Bytes::copy_from_slice(key), Bytes::copy_from_slice(value));
        self.aprox_size.fetch_add(
            key.len().saturating_add(value.len()),
            std::sync::atomic::Ordering::SeqCst,
        );
    }

    pub fn scan(&self, lower: Bound<&[u8]>, upper: Bound<&[u8]>) -> MemTableIterator {
        let mut iter = MemTableIteratorBuilder {
            map: self.map.clone(),
            iter_builder: |map| map.range((map_bound(lower), map_bound(upper))),
            current: (Bytes::new(), Bytes::new()),
        }
        .build();
        iter.next().unwrap(); // Jump to the first entry
        iter
    }
}

#[self_referencing]
pub(crate) struct MemTableIterator {
    map: Arc<SkipMap<Bytes, Bytes>>,
    #[borrows(map)]
    #[not_covariant]
    iter: crossbeam_skiplist::map::Range<'this, Bytes, (Bound<Bytes>, Bound<Bytes>), Bytes, Bytes>,
    current: (Bytes, Bytes),
}

impl Iterator for MemTableIterator {
    fn is_valid(&self) -> bool {
        self.with_current(|current| !current.0.is_empty())
    }

    fn next(&mut self) -> Result<()> {
        let entry = self.with_iter_mut(|iter| {
            iter.next()
                .map(|entry| (entry.key().clone(), entry.value().clone()))
                .unwrap_or_default()
        });
        self.with_current_mut(|current| *current = entry);
        Ok(())
    }

    fn key(&self) -> &[u8] {
        self.with_current(|current| current.0.as_ref())
    }

    fn value(&self) -> &[u8] {
        self.with_current(|current| current.1.as_ref())
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn create_table() -> MemTable {
        MemTable::new(0)
    }

    fn create_table_with_entries() -> MemTable {
        let table = MemTable::new(0);
        for i in (0..5).into_iter().rev() {
            table.set(
                format!("key-{}", i).as_bytes(),
                format!("value-{}", i).as_bytes(),
            );
        }
        table
    }

    #[test]
    fn can_set_and_get() {
        let table = create_table();
        table.set(b"hello", b"world");
        assert_eq!(&table.get(b"hello").unwrap()[..], b"world");
    }

    #[test]
    fn empty_value_returns_empty() {
        let table = create_table();
        assert!(&table.get(b"hello").is_none());
    }

    #[test]
    fn latest_put_is_returned() {
        let table = create_table();
        table.set(b"hello", b"world");
        assert_eq!(&table.get(b"hello").unwrap()[..], b"world");
        table.set(b"hello", b"blob");
        assert_eq!(&table.get(b"hello").unwrap()[..], b"blob");
    }

    #[test]
    fn empty_value_is_stored() {
        let table = create_table();
        table.set(b"hello", b"");
        assert_eq!(&table.get(b"hello").unwrap()[..], b"");
    }

    #[test]
    fn iterator_unbound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Unbounded, Bound::Unbounded);

        for i in 0..5 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }

    #[test]
    fn iterator_lower_included_bound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Included(b"key-1"), Bound::Unbounded);

        for i in 1..5 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }

    #[test]
    fn iterator_lower_excluded_bound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Excluded(b"key-1"), Bound::Unbounded);

        for i in 2..5 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }

    #[test]
    fn iterator_upper_included_bound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Unbounded, Bound::Included(b"key-3"));

        for i in 0..4 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }

    #[test]
    fn iterator_upper_excluded_bound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Unbounded, Bound::Excluded(b"key-3"));

        for i in 0..3 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }

    #[test]
    fn iterator_lower_included_upper_included_bound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Included(b"key-1"), Bound::Included(b"key-3"));

        for i in 1..4 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }

    #[test]
    fn iterator_lower_included_upper_excluded_bound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Included(b"key-1"), Bound::Excluded(b"key-3"));

        for i in 1..3 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }

    #[test]
    fn iterator_lower_excluded_upper_included_bound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Excluded(b"key-1"), Bound::Included(b"key-3"));

        for i in 2..4 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }

    #[test]
    fn iterator_lower_excluded_upper_excluded_bound() {
        let table = create_table_with_entries();
        let mut iter = table.scan(Bound::Excluded(b"key-1"), Bound::Excluded(b"key-3"));

        for i in 2..3 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
    }
}
