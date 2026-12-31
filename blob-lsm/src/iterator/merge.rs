use std::{cmp::Ordering, collections::BinaryHeap};

use crate::iterator::Iterator;

struct HeapWrapper<I: Iterator> {
    id: usize,
    iter: Box<I>,
}

impl<I: Iterator> PartialEq for HeapWrapper<I> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl<I: Iterator> Eq for HeapWrapper<I> {}

impl<I: Iterator> PartialOrd for HeapWrapper<I> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<I: Iterator> Ord for HeapWrapper<I> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.iter
            .key()
            .cmp(other.iter.key())
            .then_with(|| self.id.cmp(&other.id))
            .reverse() // Reverse to make max-heap into min-heap
    }
}

pub(crate) struct MergeIterator<I: Iterator> {
    iters: BinaryHeap<HeapWrapper<I>>,
    current: Option<HeapWrapper<I>>,
}

impl<I: Iterator> MergeIterator<I> {
    /// Assumes the provied iterators are sorted from newest to oldest.
    /// Newer iterators will take priority
    pub fn new(iters: Vec<Box<I>>) -> Self {
        assert!(!iters.is_empty());
        let mut heap: BinaryHeap<HeapWrapper<I>> = iters
            .into_iter()
            .enumerate()
            .map(|(id, iter)| HeapWrapper { id, iter })
            .collect();

        let current = heap.pop().expect("at least 1 iterator must be present");
        Self {
            iters: heap,
            current: Some(current),
        }
    }
}

impl<I: Iterator> Iterator for MergeIterator<I> {
    fn is_valid(&self) -> bool {
        self.current
            .as_ref()
            .map(|current| current.iter.is_valid())
            .unwrap_or(false)
    }

    fn next(&mut self) -> anyhow::Result<()> {
        let Some(mut current) = self.current.take() else {
            return Ok(());
        };

        current.iter.next()?;
        if current.iter.is_valid() {
            self.iters.push(current);
        }
        self.current = self.iters.pop();

        Ok(())
    }

    fn key(&self) -> &[u8] {
        self.current
            .as_ref()
            .expect("must have an iterator")
            .iter
            .key()
    }

    fn value(&self) -> &[u8] {
        self.current
            .as_ref()
            .expect("must have an iterator")
            .iter
            .value()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::iterator::mock::MockIterator;
    use bytes::Bytes;

    fn mock_iter(keys: &[&'static str]) -> Box<MockIterator> {
        Box::new(MockIterator::new(
            keys.iter()
                .map(|key| Bytes::from_static(key.as_bytes()))
                .collect(),
        ))
    }

    #[test]
    fn merges_multiple_iterators() {
        let iters = vec![
            mock_iter(&["key-1", "key-4", "key-7"]),
            mock_iter(&["key-2", "key-5", "key-8"]),
            mock_iter(&["key-3", "key-6", "key-9"]),
        ];

        let mut iter = MergeIterator::new(iters);
        let expected = [
            "key-1", "key-2", "key-3", "key-4", "key-5", "key-6", "key-7", "key-8", "key-9",
        ];

        for key in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_bytes());
            assert_eq!(iter.value(), key.as_bytes());
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn merges_multiple_iterators_2() {
        let iters = vec![
            mock_iter(&["key-2", "key-5", "key-8"]),
            mock_iter(&["key-1", "key-4", "key-7"]),
            mock_iter(&["key-3", "key-6", "key-9"]),
        ];

        let mut iter = MergeIterator::new(iters);
        let expected = [
            "key-1", "key-2", "key-3", "key-4", "key-5", "key-6", "key-7", "key-8", "key-9",
        ];

        for key in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_bytes());
            assert_eq!(iter.value(), key.as_bytes());
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn merges_multiple_iterators_3() {
        let iters = vec![
            mock_iter(&["key-3", "key-6", "key-9"]),
            mock_iter(&["key-2", "key-5", "key-8"]),
            mock_iter(&["key-1", "key-4", "key-7"]),
        ];

        let mut iter = MergeIterator::new(iters);
        let expected = [
            "key-1", "key-2", "key-3", "key-4", "key-5", "key-6", "key-7", "key-8", "key-9",
        ];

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
        let iters = vec![
            mock_iter(&["key-1", "key-4", "key-6"]),
            mock_iter(&["key-2", "key-5", "key-7"]),
            mock_iter(&["key-3"]),
        ];

        let mut iter = MergeIterator::new(iters);
        let expected = [
            "key-1", "key-2", "key-3", "key-4", "key-5", "key-6", "key-7",
        ];

        for key in expected {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_bytes());
            assert_eq!(iter.value(), key.as_bytes());
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }
}
