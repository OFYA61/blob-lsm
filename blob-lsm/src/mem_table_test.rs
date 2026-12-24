use super::*;

#[test]
fn it_sets_and_gets_values() {
    let memtable = MemTable::create(0);

    memtable.put(b"cargo", b"run");
    memtable.put(b"blob", b"happy");
    assert_eq!(&memtable.get(b"cargo").unwrap()[..], b"run");
    assert_eq!(&memtable.get(b"blob").unwrap()[..], b"happy");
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
