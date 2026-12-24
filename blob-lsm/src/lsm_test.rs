use super::*;

#[test]
fn frozen_memtables_are_in_correct_order() {
    let inner = BlobLsmInner::open(BlobLsmOptions::builder().sst_size(8096).build());

    inner.put(b"blob", b"happy");
    inner.put(b"cargo", b"run");
    inner.freeze_memtable(&inner.storage_lock.lock());
    assert_eq!(inner.storage.read().imm_memtable.len(), 1);

    inner.put(b"blob", b"happy");
    inner.put(b"cargo", b"run");
    inner.freeze_memtable(&inner.storage_lock.lock());
    assert_eq!(inner.storage.read().imm_memtable.len(), 2);

    assert_eq!(inner.storage.read().memtable.id, 2);
    assert_eq!(inner.storage.read().imm_memtable.get(0).unwrap().id, 1);
    assert_eq!(inner.storage.read().imm_memtable.get(1).unwrap().id, 0);
}

#[test]
fn it_freezes_memtable_on_capacity() {
    let inner = BlobLsmInner::open(BlobLsmOptions::builder().sst_size(16).build());
    for i in 0..10 {
        let s = format!("{}", i);
        inner.put(s.as_bytes(), s.as_bytes());
    }

    assert_eq!(inner.storage.read().imm_memtable.len(), 1);
    assert_eq!(inner.storage.read().imm_memtable.get(0).unwrap().id, 0);
    assert_eq!(inner.storage.read().memtable.id, 1);
}

#[test]
fn it_reads_values_from_the_newest_memtable() {
    let inner = BlobLsmInner::open(BlobLsmOptions::builder().sst_size(8096).build());

    assert_eq!(inner.get(b"some random key"), None);
    inner.put(b"blob", b"happy");
    inner.put(b"cargo", b"run");
    inner.put(b"hello", b"world");
    inner.freeze_memtable(&inner.storage_lock.lock());

    inner.delete(b"hello");
    inner.put(b"cargo", b"test");
    inner.freeze_memtable(&inner.storage_lock.lock());

    inner.put(b"bye", b"world");
    assert_eq!(&inner.get(b"bye").unwrap()[..], b"world");
    assert_eq!(&inner.get(b"cargo").unwrap()[..], b"test");
    assert_eq!(inner.get(b"hello"), None);
    assert_eq!(&inner.get(b"blob").unwrap()[..], b"happy");
}
