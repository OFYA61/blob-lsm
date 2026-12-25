use super::*;

#[test]
fn it_sets_and_gets_values() {
    let memtable = MemTable::create(0);

    memtable.put(b"cargo", b"run");
    memtable.put(b"blob", b"happy");
    memtable.put(b"empty", b"");
    assert_eq!(&memtable.get(b"cargo").unwrap()[..], b"run");
    assert_eq!(&memtable.get(b"blob").unwrap()[..], b"happy");
    assert_eq!(&memtable.get(b"empty").unwrap()[..], b"");
}

#[test]
fn it_overrides_existing_values() {
    let memtable = MemTable::create(0);

    memtable.put(b"cargo", b"run");
    memtable.put(b"blob", b"happy");
    assert_eq!(&memtable.get(b"cargo").unwrap()[..], b"run");
    assert_eq!(&memtable.get(b"blob").unwrap()[..], b"happy");

    memtable.put(b"cargo", b"test");
    memtable.put(b"blob", b"sad");
    assert_eq!(&memtable.get(b"cargo").unwrap()[..], b"test");
    assert_eq!(&memtable.get(b"blob").unwrap()[..], b"sad");
}

#[test]
fn unbound_scan() {
    let memtable = MemTable::create(0);

    memtable.put(b"apple", b"apple-value");
    memtable.put(b"blob", b"blob-value");
    memtable.put(b"cargo", b"");
    memtable.put(b"domino", b"domino-value");

    let mut iter = memtable.scan(Bound::Unbounded, Bound::Unbounded);

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"apple");
    assert_eq!(iter.value(), b"apple-value");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"blob");
    assert_eq!(iter.value(), b"blob-value");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"cargo");
    assert_eq!(iter.value(), b"");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"domino");
    assert_eq!(iter.value(), b"domino-value");
    iter.next();

    assert!(!iter.is_valid());
}

#[test]
fn upper_bound_scan() {
    let memtable = MemTable::create(0);

    memtable.put(b"apple", b"apple-value");
    memtable.put(b"blob", b"blob-value");
    memtable.put(b"cargo", b"");
    memtable.put(b"domino", b"domino-value");

    let mut iter = memtable.scan(Bound::Unbounded, Bound::Included(b"cargo"));

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"apple");
    assert_eq!(iter.value(), b"apple-value");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"blob");
    assert_eq!(iter.value(), b"blob-value");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"cargo");
    assert_eq!(iter.value(), b"");
    iter.next();

    assert!(!iter.is_valid());
}

#[test]
fn lower_bound_scan() {
    let memtable = MemTable::create(0);

    memtable.put(b"apple", b"apple-value");
    memtable.put(b"blob", b"blob-value");
    memtable.put(b"cargo", b"");
    memtable.put(b"domino", b"domino-value");

    let mut iter = memtable.scan(Bound::Excluded(b"apple"), Bound::Unbounded);

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"blob");
    assert_eq!(iter.value(), b"blob-value");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"cargo");
    assert_eq!(iter.value(), b"");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"domino");
    assert_eq!(iter.value(), b"domino-value");
    iter.next();

    assert!(!iter.is_valid());
}

#[test]
fn bound_scan() {
    let memtable = MemTable::create(0);

    memtable.put(b"apple", b"apple-value");
    memtable.put(b"blob", b"blob-value");
    memtable.put(b"cargo", b"");
    memtable.put(b"domino", b"domino-value");

    let mut iter = memtable.scan(Bound::Excluded(b"apple"), Bound::Excluded(b"domino"));

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"blob");
    assert_eq!(iter.value(), b"blob-value");
    iter.next();

    assert!(iter.is_valid());
    assert_eq!(iter.key(), b"cargo");
    assert_eq!(iter.value(), b"");
    iter.next();

    assert!(!iter.is_valid());
}
