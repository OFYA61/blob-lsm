## Objective
A reusable multi-way merge iterator, capable of merging multiple sorted data sources into one logically ordered stream.
## Requirements
- iterate over a single sorted source
- merge multiple sorted iterators
- resole duplicate keys
- give newer sources priority
- handle tombstones correctly
- supported bounded range scans
- hand empty and exhausted iterators
## `StorageIterator` trait
For iterators, we'll go with a cursor based iterator approach. This'll make easier to merge multiple iterators together. Each iterator implementation will adhere to the following trait:
```rust
trait StorageIterator {
	fn key(&self) -> &[u8];
	fn value(&self) -> &[u8];
	fn next(&mut self);
	/// Returns if the use can call `next`
	fn is_valid(&self) -> bool;
}
```
#### `MemTableIterator`
Iterator for `struct MemTable`. The iterator must keep an `Arc` reference to the internal `skip-map` itself to ensure that the memory does not get cleaned up while an iterator is still alive. Since we'll have an `Arc<SkipMap>` and the iterator on the `skip-map` iterator, utilize `ouroboros` crate for building the struct.
#### `MergeIterator`
An iterator which will own multiple iterators that implement `StorageIterator`.
```rust
struct Wrapper<I: StorageIterator>(usize, Box<I>);

struct MergeIterator<I: StorageIterator>{
	iters: BinaryHeap<Wrapper<I>>,
	current: Option<Wrapper<I>>
}

impl<I: StorageIterator> MergeIterator {
	/// The constructor assumes the given `iters` are sorted from newest to oldest
	fn create(iters: Vec<Box<I>>) -> Self;
}
```
Store the iterators in a `BinaryHeap` sorted by the order, first based on the current key their respective cursors are on, then based on which one is newest. `current` will contain the iterator from which the next elements must be read from.

Store each iterator in a `Box`. These values will get moved around quite often, like this only the pointer address value will get moved around.

When calling `next`, forward the cursor of the `current` iterator and *every* other iterator who's cursor has the same key (this is so that we skip older entries for the same key).
#### `LsmIterator`
At this stage, since we only have `MemTables` to iterate over
```rust
struct LsmIterator(MergeIterator<MemTableIterator>);
```
This is going to be the iterator that is exposed externally, make sure to skip over tombstone values.
#### `ForegroundIterator` (Optional)
An iterator can be held for a long time, way past after the underlying data has been flushed to disk (not present at the moment). A `ForegroundIterator` would periodically create a new underlying storage iterator, allowing the old resource to be freed.
## `scan` method on `BlobLsm` and `MemTable`
Using the iterators, implement a new `scan` method for `BlobLsm` and `MemTable`
```rust
fn scan(&self, lower: Bound<&[u8]>, upper: Bound<&[u8]>) -> RelevantIterator;
```
## External crates to use

| Crate     | Purpose                                                                       |
| --------- | ----------------------------------------------------------------------------- |
| ouroboros | Allow fields in structs to make references to other fields in the same struct |