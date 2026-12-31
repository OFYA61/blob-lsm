pub mod fused;
pub(crate) mod merge;
#[cfg(test)]
pub(crate) mod mock;
pub(crate) mod two_merge;

use anyhow::Result;

pub trait Iterator {
    /// Returns if the iterator still has elements to go through or not.
    /// Must be called before calling `next`
    fn is_valid(&self) -> bool;
    fn next(&mut self) -> Result<()>;
    fn key(&self) -> &[u8];
    fn value(&self) -> &[u8];
}
