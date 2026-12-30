use std::{ops::Bound, sync::Arc};

use bytes::{Buf, BufMut, Bytes, BytesMut};

const U16_SIZE: usize = std::mem::size_of::<u16>();

pub(crate) struct Block {
    data: Vec<u8>,
    offsets: Vec<u16>,
}

impl Block {
    pub fn encode(&self) -> Bytes {
        let mut buf =
            BytesMut::with_capacity(self.data.len() + self.offsets.len() * U16_SIZE + U16_SIZE);

        buf.extend_from_slice(&self.data);
        for offset in &self.offsets {
            buf.put_u16(*offset);
        }
        buf.put_u16(u16::try_from(self.offsets.len()).expect("block can have max u16 elements"));

        buf.freeze()
    }

    pub fn decode(buf: &[u8]) -> Result<Self, BlockDecodeError> {
        if buf.len() < U16_SIZE {
            return Err(BlockDecodeError::BufferTooShort);
        }

        let num_elements = u16::from_be_bytes([buf[buf.len() - 2], buf[buf.len() - 1]]) as usize;
        let offset_size = num_elements * U16_SIZE;
        if buf.len() < U16_SIZE + offset_size {
            return Err(BlockDecodeError::BufferTooShort);
        }
        let offset_offset = buf.len() - U16_SIZE - offset_size;

        let offset_raw = &buf[offset_offset..offset_offset + offset_size];
        let offsets: Vec<u16> = offset_raw
            .chunks(U16_SIZE)
            .map(|chunk| u16::from_be_bytes([chunk[0], chunk[1]]))
            .collect();

        let data_raw = &buf[..offset_offset];
        let data = Vec::from(data_raw);

        Ok(Self { data, offsets })
    }
}

#[derive(thiserror::Error, Debug)]
pub(crate) enum BlockDecodeError {
    #[error("buffer is too short to decode")]
    BufferTooShort,
}

pub(crate) struct BlockIterator {
    block: Arc<Block>,
    idx: usize,
    first_key: Vec<u8>,
    key: Vec<u8>,
    value_range: (usize, usize),
}

impl BlockIterator {
    pub fn new(block: Arc<Block>) -> Result<Self, BlockIteratorError> {
        let mut iter = Self {
            block,
            idx: 0,
            first_key: Vec::new(),
            key: Vec::new(),
            value_range: (0, 0),
        };
        iter.seek_to_start()?;
        Ok(iter)
    }

    pub fn key(&self) -> &[u8] {
        &self.key
    }

    pub fn value(&self) -> &[u8] {
        &self.block.data[self.value_range.0..self.value_range.1]
    }

    pub fn next(&mut self) {
        self.idx = self.idx.saturating_add(1);
        if let Err(err) = self.seek_to_idx(self.idx) {
            self.key.clear();
        }
    }

    fn is_valid(&self) -> bool {
        !self.key.is_empty() && self.idx < self.block.offsets.len()
    }

    fn seek_to_start(&mut self) -> Result<(), BlockIteratorError> {
        self.seek_to_idx(0)?;
        self.first_key.clear();
        self.first_key.extend(&self.key);
        Ok(())
    }

    fn seek_to_idx(&mut self, idx: usize) -> Result<(), BlockIteratorError> {
        let Some(offset) = self.block.offsets.get(idx) else {
            return Err(BlockIteratorError::EntryOutOfRange(idx));
        };
        self.seek_to_offset(usize::from(*offset))?;
        self.idx = idx;
        Ok(())
    }

    fn seek_to_offset(&mut self, offset: usize) -> Result<(), BlockIteratorError> {
        let data = &self.block.data;
        if data.len() < offset + U16_SIZE {
            return Err(BlockIteratorError::OffsetOutOfRange(offset));
        }
        let key_overlap_len = u16::from_be_bytes([data[offset], data[offset + 1]]) as usize;

        let offset = offset + U16_SIZE;
        if data.len() < offset + U16_SIZE {
            return Err(BlockIteratorError::OffsetOutOfRange(offset));
        }
        let rest_key_len = u16::from_be_bytes([data[offset], data[offset + 1]]) as usize;

        let offset = offset + U16_SIZE;
        if data.len() < offset + rest_key_len {
            return Err(BlockIteratorError::OffsetOutOfRange(offset));
        }
        let rest_key = &data[offset..offset + rest_key_len];

        let mut next_key = Vec::with_capacity(key_overlap_len + rest_key_len);
        next_key.extend(&self.first_key[..key_overlap_len]);
        next_key.extend(rest_key);

        let offset = offset + rest_key_len;
        if data.len() < offset + U16_SIZE {
            return Err(BlockIteratorError::OffsetOutOfRange(offset));
        }
        let value_len = u16::from_be_bytes([data[offset], data[offset + 1]]) as usize;

        let offset = offset + U16_SIZE;
        if data.len() < offset + value_len {
            return Err(BlockIteratorError::OffsetOutOfRange(offset));
        }

        if self.first_key.len() < key_overlap_len {
            return Err(BlockIteratorError::OverlapLengthInvalid(key_overlap_len));
        }

        self.key = next_key;
        self.value_range = (offset, offset + value_len);

        Ok(())
    }

    pub fn seek_to_key(&mut self, key: &[u8]) -> Result<(), BlockIteratorError> {
        let mut left = 0;
        let mut right = self.block.offsets.len();
        while left < right {
            let mut mid = (right + left) / 2;
            self.seek_to_idx(mid)?;
            match key.cmp(&self.key) {
                std::cmp::Ordering::Less => right = mid,
                std::cmp::Ordering::Greater => left = mid + 1,
                std::cmp::Ordering::Equal => return Ok(()),
            };
        }
        if left < self.block.offsets.len() {
            self.seek_to_idx(left)?;
        }
        Ok(())
    }
}

#[derive(thiserror::Error, Debug)]
pub(crate) enum BlockIteratorError {
    #[error("entry {0} is out of range")]
    EntryOutOfRange(usize),
    #[error("offset {0} is out of range")]
    OffsetOutOfRange(usize),
    #[error("overlap length is greater than the first keys length")]
    OverlapLengthInvalid(usize),
}

pub(crate) struct BlockBuilder {
    data: Vec<u8>,
    offsets: Vec<u16>,
    max_size: usize,
    first_key: Vec<u8>,
}

impl BlockBuilder {
    pub fn new(max_size: usize) -> Self {
        Self {
            data: Vec::new(),
            offsets: Vec::new(),
            max_size,
            first_key: Vec::new(),
        }
    }

    /// Return value tells if the entry has been added or not
    /// Failure to add the value means that the block size is exceeded
    pub fn add(&mut self, key: &[u8], value: &[u8]) -> bool {
        let Ok(key_len) = u16::try_from(key.len()) else {
            return false;
        };
        let Ok(value_len) = u16::try_from(value.len()) else {
            return false;
        };

        let overlap = self.get_key_overlap(key);
        let rest_len = key_len - overlap;
        let entry_size = (U16_SIZE * 3)
            .saturating_add(rest_len as usize)
            .saturating_add(value_len as usize);

        let block_is_full = self.size().saturating_add(entry_size) > self.max_size;
        let data_is_full = self.data.len() > u16::MAX as usize;
        let offset_is_full = self.offsets.len() >= u16::MAX as usize;
        if (block_is_full || data_is_full || offset_is_full) && !self.first_key.is_empty() {
            return false;
        }

        let offset = u16::try_from(self.data.len()).expect("data len should not exceed u16 value");

        self.data.put_u16(overlap);
        self.data.put_u16(rest_len);
        self.data.put(&key[overlap as usize..]);
        self.data.put_u16(value_len);
        self.data.put(value);

        self.offsets.push(offset);

        if self.first_key.is_empty() {
            self.first_key.extend(key);
        }

        true
    }

    fn get_key_overlap(&self, key: &[u8]) -> u16 {
        let iter_to = self.first_key.len().min(key.len());
        for i in 0..iter_to {
            if self.first_key[i] != key[i] {
                return u16::try_from(i).expect("key length must fit in u16");
            }
        }

        u16::try_from(iter_to).expect("key length must fit in u16")
    }

    fn size(&self) -> usize {
        self.offsets
            .len()
            .saturating_mul(U16_SIZE)
            .saturating_add(self.data.len())
            + U16_SIZE
    }

    pub fn build(self) -> Block {
        Block {
            data: self.data,
            offsets: self.offsets,
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn roundtrip(block: Block) -> Block {
        let encoded = block.encode();
        Block::decode(&encoded).unwrap()
    }

    #[test]
    fn build_and_iterate_block() {
        let mut builder = BlockBuilder::new(4096);
        for i in 0..5 {
            assert!(builder.add(
                format!("key-{}", i).as_bytes(),
                format!("value-{}", i).as_bytes(),
            ));
        }

        let block = Arc::new(builder.build());
        let mut iter = BlockIterator::new(block).unwrap();

        assert!(iter.is_valid());
        for i in 0..5 {
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("value-{}", i).as_bytes());
            iter.next();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn encode_decode_roundtrip() {
        let mut builder = BlockBuilder::new(4096);
        let entries: Vec<(Vec<u8>, Vec<u8>)> = (0..5)
            .map(|i| {
                (
                    format!("key-{}", i).into_bytes(),
                    format!("value-{}", i).into_bytes(),
                )
            })
            .collect();

        for (key, value) in &entries {
            assert!(builder.add(key, value));
        }

        let block = roundtrip(builder.build());
        let mut iter = BlockIterator::new(Arc::new(block)).unwrap();

        for (key, value) in &entries {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_slice());
            assert_eq!(iter.value(), value.as_slice());
            iter.next();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn encode_decode_roundtrip_with_shared_prefixes() {
        let mut builder = BlockBuilder::new(4096);
        let entries: Vec<(&[u8], &[u8])> = vec![
            (b"prefix-a", b"1"),
            (b"prefix-b", b"22"),
            (b"prefix", b"333"),
            (b"pre", b"4"),
            (b"prefix-ab", b"5"),
            (b"other", b"6"),
        ];

        for (key, value) in &entries {
            assert!(builder.add(key, value));
        }

        let block = roundtrip(builder.build());
        let mut iter = BlockIterator::new(Arc::new(block)).unwrap();

        for (key, value) in &entries {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), *key);
            assert_eq!(iter.value(), *value);
            iter.next();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn add_rejects_entry_when_block_is_full() {
        let mut builder = BlockBuilder::new(34);
        assert!(builder.add(b"key-0", b"val-0"));
        assert!(builder.add(b"key-1", b"val-1"));
        assert!(!builder.add(b"key-2", b"val-2"));
        assert!(!builder.add(b"key-3", b"val-3"));

        let block = roundtrip(builder.build());
        let mut iter = BlockIterator::new(Arc::new(block)).unwrap();

        for i in 0..2 {
            assert!(iter.is_valid());
            assert_eq!(iter.key(), format!("key-{}", i).as_bytes());
            assert_eq!(iter.value(), format!("val-{}", i).as_bytes());
            iter.next();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn seek_to_key_middle_of_block() {
        let mut builder = BlockBuilder::new(4096);
        let keys: [&[u8]; 5] = [b"key-1", b"key-3", b"key-5", b"key-7", b"key-9"];
        for key in keys {
            assert!(builder.add(key, key));
        }

        let block = roundtrip(builder.build());
        let mut iter = BlockIterator::new(Arc::new(block)).unwrap();
        iter.seek_to_key(b"key-5").unwrap();

        assert!(iter.is_valid());
        assert_eq!(iter.key(), b"key-5");
        assert_eq!(iter.value(), b"key-5");
    }

    #[test]
    fn seek_to_key_lands_on_next_smallest_key_when_key_is_missing() {
        let mut builder = BlockBuilder::new(4096);
        let keys: [&[u8]; 5] = [b"key-1", b"key-3", b"key-5", b"key-7", b"key-9"];
        for key in keys {
            assert!(builder.add(key, key));
        }

        let block = roundtrip(builder.build());
        let mut iter = BlockIterator::new(Arc::new(block)).unwrap();
        iter.seek_to_key(b"key-6").unwrap();

        assert!(iter.is_valid());
        assert_eq!(iter.key(), b"key-7");
        assert_eq!(iter.value(), b"key-7");
    }

    #[test]
    fn decode_rejects_short_buffer() {
        assert!(matches!(
            Block::decode(&[]),
            Err(BlockDecodeError::BufferTooShort)
        ));
        assert!(matches!(
            Block::decode(&[0]),
            Err(BlockDecodeError::BufferTooShort)
        ));
        assert!(matches!(
            Block::decode(&[0, 0, 0, 5]),
            Err(BlockDecodeError::BufferTooShort)
        ));
    }
}
