use crate::iterator::Iterator;

pub struct FusedIterator<I: Iterator> {
    iter: I,
    failed: bool,
}

impl<I: Iterator> FusedIterator<I> {
    pub(crate) fn new(iter: I) -> Self {
        Self {
            iter,
            failed: false,
        }
    }
}

impl<I: Iterator> Iterator for FusedIterator<I> {
    fn is_valid(&self) -> bool {
        !self.failed && self.iter.is_valid()
    }

    fn next(&mut self) -> anyhow::Result<()> {
        if self.failed {
            anyhow::bail!("iterator failed already");
        }

        if !self.iter.is_valid() {
            self.failed = true;
            anyhow::bail!("iterator not valid");
        }

        if let Err(err) = self.iter.next() {
            self.failed = true;
            return Err(err);
        }

        Ok(())
    }

    fn key(&self) -> &[u8] {
        if self.failed {
            return &[];
        }
        self.iter.key()
    }

    fn value(&self) -> &[u8] {
        if self.failed {
            return &[];
        }
        self.iter.value()
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::iterator::mock::MockIterator;
    use bytes::Bytes;

    #[test]
    fn iterates_and_fuses_after_end() {
        let mut iter = FusedIterator::new(MockIterator::new(vec![
            Bytes::from_static(b"key-1"),
            Bytes::from_static(b"key-2"),
            Bytes::from_static(b"key-3"),
        ]));

        for key in ["key-1", "key-2", "key-3"] {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_bytes());
            assert_eq!(iter.value(), key.as_bytes());
            iter.next().unwrap();
        }

        assert!(!iter.is_valid());
        assert!(iter.next().is_err());
        assert!(!iter.is_valid());
        assert!(iter.next().is_err());
        assert!(!iter.is_valid());
    }

    #[test]
    fn empty_iterator_is_invalid_and_fails_on_next() {
        let mut iter = FusedIterator::new(MockIterator::new(Vec::new()));

        assert!(!iter.is_valid());
        assert!(iter.next().is_err());
        assert!(!iter.is_valid());
        assert!(iter.next().is_err());
        assert!(!iter.is_valid());
    }
}
