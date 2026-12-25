use std::ops::Bound;

use bytes::Bytes;

pub mod lsm;
pub mod merge;

/// Iterator trait for different kinds of iterators
/// Before calling `key()` or `value()`, check if the iterator `is_valid`
/// If `is_valid` is `false`, `key()` or `value()` can panic.
pub trait StorageIterator {
    fn key(&self) -> &[u8];
    fn value(&self) -> &[u8];
    fn next(&mut self);
    fn is_valid(&self) -> bool;
}

pub(crate) fn map_bound(bound: Bound<&[u8]>) -> Bound<Bytes> {
    match bound {
        Bound::Included(slice) => Bound::Included(Bytes::copy_from_slice(slice)),
        Bound::Excluded(slice) => Bound::Excluded(Bytes::copy_from_slice(slice)),
        Bound::Unbounded => Bound::Unbounded,
    }
}
