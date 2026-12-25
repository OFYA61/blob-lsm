use std::ops::Bound;

use super::*;
use crate::iterators::merge::MergeIterator;
use crate::mem_table::MemTable;

#[test]
fn it_skips_tombstones() {
    let table = MemTable::create(0);
    table.put(b"a", b"value-a");
    table.put(b"b", b"");
    table.put(b"c", b"value-c");

    let merge = MergeIterator::create(vec![Box::new(
        table.scan(Bound::Unbounded, Bound::Unbounded),
    )]);
    let mut iter = LsmIterator::create(merge);

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"a");
    assert_eq!(iter.value(), b"value-a");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"c");
    assert_eq!(iter.value(), b"value-c");
    iter.next();

    assert!(!iter.is_valid());
}

#[test]
fn it_skips_trailing_tombstone() {
    let table = MemTable::create(0);
    table.put(b"a", b"value-a");
    table.put(b"b", b"");

    let merge = MergeIterator::create(vec![Box::new(
        table.scan(Bound::Unbounded, Bound::Unbounded),
    )]);
    let mut iter = LsmIterator::create(merge);

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"a");
    assert_eq!(iter.value(), b"value-a");
    iter.next();

    assert!(!iter.is_valid());
}
