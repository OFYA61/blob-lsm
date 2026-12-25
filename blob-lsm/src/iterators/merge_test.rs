use std::ops::Bound;

use super::*;
use crate::mem_table::MemTable;

fn make_table(id: usize, entries: &[(&[u8], &[u8])]) -> MemTable {
    let table = MemTable::create(id);
    for (key, value) in entries {
        table.put(key, value);
    }
    table
}

fn collect(iter: &mut impl StorageIterator) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut entries = Vec::new();
    while iter.is_valid() {
        entries.push((iter.key().to_vec(), iter.value().to_vec()));
        iter.next();
    }
    entries
}

#[test]
fn merges_three_tables_with_distinct_keys() {
    let newest = make_table(0, &[(b"b", b"new-b"), (b"e", b"new-e")]);
    let middle = make_table(1, &[(b"a", b"middle-a"), (b"d", b"middle-d")]);
    let oldest = make_table(2, &[(b"c", b"oldest-c"), (b"f", b"oldest-f")]);

    let mut iter = MergeIterator::create(vec![
        Box::new(newest.scan(Bound::Unbounded, Bound::Unbounded)),
        Box::new(middle.scan(Bound::Unbounded, Bound::Unbounded)),
        Box::new(oldest.scan(Bound::Unbounded, Bound::Unbounded)),
    ]);

    assert_eq!(
        collect(&mut iter),
        vec![
            (b"a".to_vec(), b"middle-a".to_vec()),
            (b"b".to_vec(), b"new-b".to_vec()),
            (b"c".to_vec(), b"oldest-c".to_vec()),
            (b"d".to_vec(), b"middle-d".to_vec()),
            (b"e".to_vec(), b"new-e".to_vec()),
            (b"f".to_vec(), b"oldest-f".to_vec()),
        ]
    );
    assert!(!iter.is_valid());
}

#[test]
fn newer_tables_override_older_values_including_tombstones() {
    let newest = make_table(0, &[(b"b", b"new-b"), (b"d", b"")]);
    let middle = make_table(
        1,
        &[
            (b"a", b"middle-a"),
            (b"b", b"middle-b"),
            (b"c", b"middle-c"),
        ],
    );
    let oldest = make_table(
        2,
        &[
            (b"b", b"oldest-b"),
            (b"c", b"oldest-c"),
            (b"d", b"oldest-d"),
        ],
    );

    let mut iter = MergeIterator::create(vec![
        Box::new(newest.scan(Bound::Unbounded, Bound::Unbounded)),
        Box::new(middle.scan(Bound::Unbounded, Bound::Unbounded)),
        Box::new(oldest.scan(Bound::Unbounded, Bound::Unbounded)),
    ]);

    assert_eq!(
        collect(&mut iter),
        vec![
            (b"a".to_vec(), b"middle-a".to_vec()),
            (b"b".to_vec(), b"new-b".to_vec()),
            (b"c".to_vec(), b"middle-c".to_vec()),
            (b"d".to_vec(), b"".to_vec()),
        ]
    );
    assert!(!iter.is_valid());
}
