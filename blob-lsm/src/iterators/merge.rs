#[cfg(test)]
#[path = "merge_test.rs"]
mod merge_test;

use std::collections::BinaryHeap;

use crate::iterators::StorageIterator;

struct HeapWrapper<I: StorageIterator> {
    idx: usize,
    iter: Box<I>,
}

impl<I: StorageIterator> Ord for HeapWrapper<I> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.iter
            .key()
            .cmp(other.iter.key())
            .then(self.idx.cmp(&other.idx))
            .reverse() // std BinaryHeap is a max-heap, so reverse the comparison
    }
}

impl<I: StorageIterator> PartialOrd for HeapWrapper<I> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<I: StorageIterator> Eq for HeapWrapper<I> {}

impl<I: StorageIterator> PartialEq for HeapWrapper<I> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

pub(crate) struct MergeIterator<I: StorageIterator> {
    iters: BinaryHeap<HeapWrapper<I>>,
    current: Option<HeapWrapper<I>>,
}

impl<I: StorageIterator> MergeIterator<I> {
    /// Assumes that the given iterators are from newest to oldest
    pub(crate) fn create(iters: Vec<Box<I>>) -> Self {
        let mut heap = BinaryHeap::new();
        for (idx, iter) in iters.into_iter().enumerate() {
            if iter.is_valid() {
                heap.push(HeapWrapper { idx, iter });
            }
        }

        let current = heap.pop();
        Self {
            iters: heap,
            current,
        }
    }
}

impl<I: StorageIterator> StorageIterator for MergeIterator<I> {
    fn key(&self) -> &[u8] {
        self.current
            .as_ref()
            .expect("called key on invalid MergeIterator")
            .iter
            .key()
    }

    fn value(&self) -> &[u8] {
        self.current
            .as_ref()
            .expect("called value on invalid MergeIterator")
            .iter
            .value()
    }

    fn next(&mut self) {
        let Some(mut current) = self.current.take() else {
            return;
        };

        let current_key = current.iter.key();
        while self
            .iters
            .peek()
            .is_some_and(|wrap| wrap.iter.key() == current_key)
        {
            let mut duplicate = self.iters.pop().expect("peeked iter is not present");
            duplicate.iter.next();
            if duplicate.iter.is_valid() {
                self.iters.push(duplicate);
            }
        }

        current.iter.next();
        if current.iter.is_valid() {
            self.iters.push(current);
        }

        self.current = self.iters.pop();
    }

    fn is_valid(&self) -> bool {
        self.current
            .as_ref()
            .is_some_and(|current| current.iter.is_valid())
    }
}
