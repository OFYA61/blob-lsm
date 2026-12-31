use bytes::Bytes;

use crate::iterator::Iterator;

/// An interator for use in unit tests
/// The keys have the same contents as their respective values
pub(crate) struct MockIterator {
    values: Vec<Bytes>,
    index: usize,
}

impl MockIterator {
    pub fn new(values: Vec<Bytes>) -> Self {
        Self { values, index: 0 }
    }
}

impl Iterator for MockIterator {
    fn is_valid(&self) -> bool {
        self.index < self.values.len()
    }

    fn next(&mut self) -> anyhow::Result<()> {
        self.index += 1;
        Ok(())
    }

    fn key(&self) -> &[u8] {
        self.value()
    }

    fn value(&self) -> &[u8] {
        &self.values[self.index]
    }
}
