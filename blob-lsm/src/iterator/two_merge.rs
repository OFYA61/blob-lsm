use crate::iterator::Iterator;

pub(crate) struct TwoMergeIterator<A: Iterator, B: Iterator> {
    iter_a: A,
    iter_b: B,
    a_active: bool,
}

impl<A: Iterator, B: Iterator> TwoMergeIterator<A, B> {
    /// `iter_a` takes precdence over `iter_b`
    pub fn new(iter_a: A, iter_b: B) -> Self {
        let mut iter = Self {
            iter_a,
            iter_b,
            a_active: true,
        };
        iter.rotate();
        iter
    }

    fn rotate(&mut self) {
        self.a_active = match (self.iter_a.is_valid(), self.iter_b.is_valid()) {
            (true, true) => self.iter_a.key() <= self.iter_b.key(),
            (true, false) => true,
            (false, true) => false,
            (false, false) => self.a_active,
        };
    }
}

impl<A: Iterator, B: Iterator> Iterator for TwoMergeIterator<A, B> {
    fn is_valid(&self) -> bool {
        match self.a_active {
            true => self.iter_a.is_valid(),
            false => self.iter_b.is_valid(),
        }
    }

    fn next(&mut self) -> anyhow::Result<()> {
        match self.a_active {
            true => self.iter_a.next(),
            false => self.iter_b.next(),
        }?;

        self.rotate();

        Ok(())
    }

    fn key(&self) -> &[u8] {
        match self.a_active {
            true => self.iter_a.key(),
            false => self.iter_b.key(),
        }
    }

    fn value(&self) -> &[u8] {
        match self.a_active {
            true => self.iter_a.value(),
            false => self.iter_b.value(),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::iterator::mock::MockIterator;
    use bytes::Bytes;

    fn mock_iter(keys: &[&'static str]) -> MockIterator {
        MockIterator::new(
            keys.iter()
                .map(|key| Bytes::from_static(key.as_bytes()))
                .collect(),
        )
    }

    #[test]
    fn merges_two_sorted_iterators() {
        let iter_a = mock_iter(&["key-1", "key-3", "key-5"]);
        let iter_b = mock_iter(&["key-2", "key-4", "key-6"]);
        let mut iter = TwoMergeIterator::new(iter_a, iter_b);

        let expected = ["key-1", "key-2", "key-3", "key-4", "key-5", "key-6"];
        for key in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_bytes());
            assert_eq!(iter.value(), key.as_bytes());
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn merges_iterators_with_different_lengths() {
        let iter_a = mock_iter(&["key-2", "key-4", "key-6"]);
        let iter_b = mock_iter(&["key-1", "key-3"]);
        let mut iter = TwoMergeIterator::new(iter_a, iter_b);

        let expected = ["key-1", "key-2", "key-3", "key-4", "key-6"];
        for key in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_bytes());
            assert_eq!(iter.value(), key.as_bytes());
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }
}
