pub mod fused;
pub(crate) mod merge;
#[cfg(test)]
pub(crate) mod mock;
pub(crate) mod two_merge;

use std::ops::Bound;

use anyhow::Result;
use bytes::Bytes;

pub trait Iterator {
    /// Returns if the iterator still has elements to go through or not.
    /// Must be called before calling `next`
    fn is_valid(&self) -> bool;
    fn next(&mut self) -> Result<()>;
    fn key(&self) -> &[u8];
    fn value(&self) -> &[u8];
}

pub(crate) fn map_bound(bound: Bound<&[u8]>) -> Bound<Bytes> {
    match bound {
        Bound::Included(val) => Bound::Included(Bytes::copy_from_slice(val)),
        Bound::Excluded(val) => Bound::Excluded(Bytes::copy_from_slice(val)),
        Bound::Unbounded => Bound::Unbounded,
    }
}
