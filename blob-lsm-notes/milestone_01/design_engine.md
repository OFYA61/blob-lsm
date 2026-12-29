# Design: Engine

The engine has 3 sources of data, from newest to oldest:
1. `MemTable`: the active memtable to which all writes go to
2. `Immutable MemTables`: the memtables which filled up and got frozen, stored from newest to oldest
3. `SSTables`: on disk data stores that got flushed previously, stored from newest to oldest

## Invariants

- reads and writes must not block each other
- an iterators data source must be kept alive until itself is dropped
- `MemTable` freezing must not block reads and scans
- `MemTable` flushing must not block reads and scans

## Actions

### Action: Read

Read the given key's value by searching it in the following order:
1. `MemTable`
2. `Immutable Memtables` in the order in which they appear
3. `SSTables` in the order in which they appear, if the key is in their bloom filter

#### Invariants

- newer entries **must** get priority over older entries
- a tombstone mark newer than an old value **must** take priority

### Action: Scan

Scan a range of keys in the same order as the [read action](#action-read). Cursor based iterators are preferable for making joins easier.

A common interface `Iterator` will be needed to join multiple iterators
```rust
trait Iterator {
    /// If we've reached the end or not
    fn is_valid(&self) -> bool;
    /// Move unto the next key-value pair
    fn next(&self);
    /// The current key
    fn key(&self) -> &[u8];
    /// The current value
    fn value(&self) -> &[u8];
}
```

Iterators to implement:
- `MergeIterator<I>`: an iterator that merges iterators of the same kind (e.g. the `MemTables` that we have in memory). It must keep track of which iterator to use next based on their key value and which one is newest
- `TwoMergeIterator<A, B>`: same as `MergeIterator<I>`, but it merges only 2 iterators, and these can be of different types (e.g. an iterator over `MemTables` with an iterator of the `SSTables`)
- `MemTableIterator`: iterator on a `MemTable`
- `BlockIterator`: an iterator over a data-block inside of an `SSTable` (this one doesn't require the `Iterator` trait since it won't be merged with other iterator types)
- `SSTableIterator`: an iterator over the `SSTable`. It will have a single `BlockIterator` inside of it that it generates on demand. If the current `BlockIterator` is done, load the next one
- `LsmIterator`: skips over tombstone values
- `FusedIterator`: top level iterator returned to the caller, becomes permenantly invalid on error (e.g. file IO)

#### Invariants

- all iterators must provide the latest version of a key's value
- all iterators must treat an empty value that is the latest entry of a key as a tombstone
- iteratores provided to the merge iterators must be provided in order from newest to oldest to preserve the read invariant
- all tierators must provide the key-value pair in sorted order by key

### Action: Put

A put must always go to the `MemTable`. If the `MemTable` exceedes the size limit for an SSTable (2 MiB by default), freeze.

**Note**: a delete is a put with an empty `value`.

### Invariants

- only a single thread must freeze a `MemTable`
- the puts must always go to the newest `MemTable`
- puts must override the existing value on the newest `MemTable` if present

### Action: `MemTable` flushing

When we reach a set maximum number of `Immutable MemTables`, flush the oldest one onto disk.

#### Invariants

- only a single thread must flush a memtable
- the generated `SSTable` must have the same ID as the flushed `MemTable`
- the flushed `MemTable` must be the oldest `MemTable`

### Block Cache

To improve performance, store the blocks that are read from disk in a cache. Blocks are read-only, thus we can store them in a cache for as long as needed.
