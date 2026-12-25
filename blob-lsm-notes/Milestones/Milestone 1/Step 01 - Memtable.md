## Objective
An ordered in-memory storage structure with mutable and immutable states.
## Requirements
- insert and update key-value pairs
- support deletion markers (tombstones)
- track approximate memory consumption
- freeze mutable memtable into an immutable one
- allow concurrent readers while a memtable is being frozen or read
## MemTable Design
Use a `skip-map` for the memtable. A `skip-map` is a sorted key-value store which utilizes a `skip-list` under the hood. Utilize the `crossbeam_skiplist` crate, ready made for concurrent programs. Hold the keys and values as raw byte slices. Utilize the `bytes` crate to simplify working with byte slices.
```rust
pub struct MemTable {
    id: usize,
    map: Arc<SkipMap<Bytes, Bytes>>,
    aprox_size: AtomicUsize,
}

impl MemTable {
	fn create(id: usize) -> Self;
	fn get(self, key: &[u8]) -> Option<Bytes>;
	fn put(self, key: &[u8], value: &[u8]);
}
```
## BlobLsm design
`struct BlobLsm` will be the top level struct that is going to be exposed. This'll be the engine itself. In order to allow concurrent access to it, it'll have the following structure:
```rust
struct BlobLsm {
	inner: Arc<BlobLsmInner>
}

impl BlobLsm {
	fn open(options: BlobLsmOptions) -> Self;
	
	/// Defer to the `inner` methods
    fn get(&self, key: &[u8]) -> Option<Bytes>;
    fn put(&self, key: &[u8], value: &[u8]);
    fn delete(&self, key: &[u8]);
}
```
where `BlobLsmInner` is going to contain all the state. Wrapping it in an `Arc` allows multiple processes to create a reference to it.
```rust
struct BlobLsmStorage {
	/// Active memtable
	memtable: Arc<MemTable>,
	/// Immutable memtables
	imm_memtable: Vec<Arc<MemTable>>
}

struct BlobLsmInner {
	options: BlobLsmOptions,
	/// Inner `Arc` is to hold an immutable snapshot of the storage.
	/// `RwLock` is to protect the pointer to the active snapshot
	/// Outer `Arc` lets multiple threads safely share the lock
	storage: Arc<RwLock<Arc<BlobLsmStorage>>>,
	storage_lock: Mutex<()>,
}

impl BlobLsmInner {
    fn get(&self, key: &[u8]) -> Option<Bytes>; 
    fn put(&self, key: &[u8], value: &[u8]); 
	/// Defer to the put method with empty `value`
    fn delete(&self, key: &[u8]);
    fn freeze_memtable(&self, _storage_lock: &MutexGuard<'_, ()>);
}
```
on `put`, check the size of the current memtable. If it's past the set threshold, lock the `storage_lock` and freeze it, and create a new memtable.
## External crates to introduce
| Crate                | Purpose                                           |
| -------------------- | ------------------------------------------------- |
| `crossbeam-skiplist` | Concurrent ordered skip list for memtable storage |
| `parking_lot`        | Alternative synchronization primitives            |
| `bytes`              | Efficient byte buffers and shared byte storage    |