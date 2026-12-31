use std::sync::Arc;

use anyhow::{Context, Result, bail};
use bytes::{BufMut, Bytes, BytesMut};

const U16_SIZE: usize = std::mem::size_of::<u16>();
const U32_SIZE: usize = std::mem::size_of::<u32>();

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

    pub fn decode(buf: &[u8]) -> Result<Self> {
        if buf.len() < U16_SIZE {
            bail!("buffer is too short to decode");
        }

        let num_elements = u16::from_be_bytes([buf[buf.len() - 2], buf[buf.len() - 1]]) as usize;
        let offset_size = num_elements * U16_SIZE;
        if buf.len() < U16_SIZE + offset_size {
            bail!("buffer is too short to decode");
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

    pub fn size(&self) -> usize {
        self.data
            .len()
            .saturating_add(self.offsets.len().saturating_mul(U16_SIZE))
            .saturating_add(U16_SIZE)
    }
}

pub(crate) struct BlockMeta {
    pub offset: u32,
    first_key: Vec<u8>,
    last_key: Vec<u8>,
}

impl BlockMeta {
    pub fn new(offset: u32, first_key: Vec<u8>, last_key: Vec<u8>) -> Self {
        Self {
            offset,
            first_key,
            last_key,
        }
    }

    pub fn encode(&self, buf: &mut Vec<u8>) -> Result<()> {
        let size = U32_SIZE + U16_SIZE * 2 + self.first_key.len() + self.last_key.len();
        buf.reserve(size);
        buf.extend_from_slice(&self.offset.to_be_bytes());
        buf.extend_from_slice(
            &u16::try_from(self.first_key.len())
                .context("first key length doesn't fit u16")?
                .to_be_bytes(),
        );
        buf.extend_from_slice(&self.first_key);
        buf.extend_from_slice(
            &u16::try_from(self.last_key.len())
                .context("last key length doesn't fit in u16")?
                .to_be_bytes(),
        );
        buf.extend_from_slice(&self.last_key);

        Ok(())
    }

    pub fn decode(buf: &[u8]) -> Result<Self> {
        if buf.len() < U32_SIZE + U16_SIZE * 2 {
            bail!("buffer is too short to decode");
        }

        let offset = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]);

        let buf_offset = U32_SIZE;
        let first_key_length = u16::from_be_bytes([buf[buf_offset], buf[buf_offset + 1]]) as usize;

        let buf_offset = buf_offset + U16_SIZE;
        if buf.len() < buf_offset + first_key_length {
            bail!("buffer is too short to decode");
        }
        let first_key = buf[buf_offset..buf_offset + first_key_length].to_vec();

        let buf_offset = buf_offset + first_key_length;
        if buf.len() < buf_offset + U16_SIZE {
            bail!("buffer is too short to decode");
        }
        let last_key_length = u16::from_be_bytes([buf[buf_offset], buf[buf_offset + 1]]) as usize;

        let buf_offset = buf_offset + U16_SIZE;
        if buf.len() != buf_offset + last_key_length {
            bail!("buffer is too long, there are unprocessed bytes in the stream");
        }
        let last_key = buf[buf_offset..buf_offset + last_key_length].to_vec();

        Ok(Self {
            offset,
            first_key,
            last_key,
        })
    }

    pub fn first_key(&self) -> &[u8] {
        &self.first_key
    }

    pub fn last_key(&self) -> &[u8] {
        &self.last_key
    }
}

// Assumes the given block is valid according to the invariants
pub(crate) struct BlockIterator {
    block: Arc<Block>,
    idx: usize,
    first_key: Vec<u8>,
    key: Vec<u8>,
    value_range: (usize, usize),
}

impl BlockIterator {
    pub fn new(block: Arc<Block>) -> Self {
        let mut iter = Self {
            block,
            idx: 0,
            first_key: Vec::new(),
            key: Vec::new(),
            value_range: (0, 0),
        };
        iter.seek_to_start();
        iter
    }

    pub fn create_and_seek_to(block: Arc<Block>, key: &[u8]) -> Self {
        let mut iter = Self::new(block);
        iter.seek_to_key(key);
        iter
    }

    pub fn key(&self) -> &[u8] {
        &self.key
    }

    pub fn value(&self) -> &[u8] {
        &self.block.data[self.value_range.0..self.value_range.1]
    }

    pub fn next(&mut self) {
        self.idx = self.idx.saturating_add(1);
        if self.idx < self.block.offsets.len() {
            self.seek_to_idx(self.idx);
        } else {
            self.key.clear();
        }
    }

    pub fn is_valid(&self) -> bool {
        !self.key.is_empty() && self.idx < self.block.offsets.len()
    }

    pub fn seek_to_start(&mut self) {
        self.seek_to_idx(0);
        self.first_key.clear();
        self.first_key.extend(&self.key);
    }

    pub fn seek_to_end(&mut self) {
        self.seek_to_idx(self.block.offsets.len() - 1);
    }

    fn seek_to_idx(&mut self, idx: usize) {
        let offset = self
            .block
            .offsets
            .get(idx)
            .expect("should not supply invalid idx");
        self.seek_to_offset(usize::from(*offset));
        self.idx = idx;
    }

    fn seek_to_offset(&mut self, offset: usize) {
        let data = &self.block.data;
        let key_overlap_len = u16::from_be_bytes([data[offset], data[offset + 1]]) as usize;

        let offset = offset + U16_SIZE;
        let rest_key_len = u16::from_be_bytes([data[offset], data[offset + 1]]) as usize;

        let offset = offset + U16_SIZE;
        let rest_key = &data[offset..offset + rest_key_len];

        let mut next_key = Vec::with_capacity(key_overlap_len + rest_key_len);
        next_key.extend(&self.first_key[..key_overlap_len]);
        next_key.extend(rest_key);

        let offset = offset + rest_key_len;
        let value_len = u16::from_be_bytes([data[offset], data[offset + 1]]) as usize;

        let offset = offset + U16_SIZE;

        self.key = next_key;
        self.value_range = (offset, offset + value_len);
    }

    pub fn seek_to_key(&mut self, key: &[u8]) {
        let mut left = 0;
        let mut right = self.block.offsets.len();
        while left < right {
            let mid = (right + left) / 2;
            self.seek_to_idx(mid);
            match key.cmp(&self.key) {
                std::cmp::Ordering::Less => right = mid,
                std::cmp::Ordering::Greater => left = mid + 1,
                std::cmp::Ordering::Equal => return,
            };
        }
        if left < self.block.offsets.len() {
            self.seek_to_idx(left);
        }
    }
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

    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn roundtrip(block: Block) -> Block {
        let encoded = block.encode();
        Block::decode(&encoded).unwrap()
    }

    fn meta_roundtrip(meta: BlockMeta) -> BlockMeta {
        let mut buf = Vec::new();
        meta.encode(&mut buf).unwrap();
        BlockMeta::decode(&buf).unwrap()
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
        let mut iter = BlockIterator::new(block);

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
        let mut iter = BlockIterator::new(Arc::new(block));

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
        let mut iter = BlockIterator::new(Arc::new(block));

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
        let mut iter = BlockIterator::new(Arc::new(block));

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
        let mut iter = BlockIterator::new(Arc::new(block));
        iter.seek_to_key(b"key-5");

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
        let mut iter = BlockIterator::new(Arc::new(block));
        iter.seek_to_key(b"key-6");

        assert!(iter.is_valid());
        assert_eq!(iter.key(), b"key-7");
        assert_eq!(iter.value(), b"key-7");
    }

    #[test]
    fn seek_to_end_lands_on_last_key() {
        let mut builder = BlockBuilder::new(4096);
        let keys: [&[u8]; 5] = [b"key-1", b"key-3", b"key-5", b"key-7", b"key-9"];
        for key in keys {
            assert!(builder.add(key, key));
        }

        let block = roundtrip(builder.build());
        let mut iter = BlockIterator::new(Arc::new(block));
        iter.seek_to_end();

        assert!(iter.is_valid());
        assert_eq!(iter.key(), b"key-9");
        assert_eq!(iter.value(), b"key-9");

        iter.next();
        assert!(!iter.is_valid());
    }

    #[test]
    fn encode_decode_block_meta_roundtrip() {
        let meta = BlockMeta::new(42, b"key-0".to_vec(), b"key-4".to_vec());

        let meta = meta_roundtrip(meta);

        assert_eq!(meta.offset, 42);
        assert_eq!(meta.first_key.as_slice(), b"key-0");
        assert_eq!(meta.last_key.as_slice(), b"key-4");
    }

    #[test]
    fn encode_block_meta_rejects_key_that_does_not_fit_u16() {
        let too_long = vec![b'a'; u16::MAX as usize + 1];
        let meta = BlockMeta::new(0, too_long, Vec::new());
        let mut buf = Vec::new();

        assert!(meta.encode(&mut buf).is_err());
    }

    #[test]
    fn decode_block_meta_rejects_short_buffer() {
        for buf in [&[][..], &[0; U32_SIZE + U16_SIZE * 2 - 1][..]] {
            let err = BlockMeta::decode(buf).err().unwrap();
            assert_eq!(err.to_string(), "buffer is too short to decode");
        }
    }

    #[test]
    fn decode_block_meta_rejects_extra_bytes() {
        let meta = BlockMeta::new(1, b"a".to_vec(), b"b".to_vec());
        let mut buf = Vec::new();
        meta.encode(&mut buf).unwrap();
        buf.push(0);

        let err = BlockMeta::decode(&buf).err().unwrap();
        assert_eq!(
            err.to_string(),
            "buffer is too long, there are unprocessed bytes in the stream"
        );
    }

    #[test]
    fn decode_rejects_short_buffer() {
        for buf in [&[][..], &[0][..], &[0, 0, 0, 5][..]] {
            let err = Block::decode(buf).err().unwrap();
            assert_eq!(err.to_string(), "buffer is too short to decode");
        }
    }
}
