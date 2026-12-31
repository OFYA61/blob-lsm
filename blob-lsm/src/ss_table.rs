pub(crate) mod block;
mod bloom;
mod file;

use anyhow::{Context, Result};
use bytes::BufMut;
use std::{path::Path, sync::Arc};

use crate::{
    iterator::Iterator,
    ss_table::{
        block::{Block, BlockBuilder, BlockIterator, BlockMeta},
        bloom::Bloom,
        file::SSTableFile,
    },
};

fn hash_key(key: &[u8]) -> u32 {
    xxhash_rust::xxh32::xxh32(key, 0)
}

pub(crate) struct SSTable {
    id: usize,
    file: SSTableFile,
    block_metas: Vec<BlockMeta>,
    block_meta_offset: usize,
    first_key: Vec<u8>,
    last_key: Vec<u8>,
    bloom: Bloom,
}

impl SSTable {
    pub fn may_contain(&self, key: &[u8]) -> bool {
        self.bloom.may_contain(hash_key(key))
    }

    pub fn get_block_for_key(&self, key: &[u8]) -> Result<Arc<Block>> {
        let idx = self.get_block_idx_for_key(key);
        self.get_block_by_idx(idx)
    }

    fn get_block_idx_for_key(&self, key: &[u8]) -> usize {
        let mut left = 0;
        let mut right = self.block_metas.len();
        while left < right {
            let mid = (right + left) / 2;
            let meta = self
                .block_metas
                .get(mid)
                .expect("mid cannot be out of bounds");
            if meta.first_key() <= key && key <= meta.last_key() {
                return mid;
            }
            if key < meta.first_key() {
                right = mid;
            } else if meta.last_key() < key {
                left = mid + 1;
            }
        }

        left
    }

    fn get_block_by_idx(&self, idx: usize) -> Result<Arc<Block>> {
        let meta = self
            .block_metas
            .get(idx)
            .expect("idx canont be out of bounds");

        let start_at = meta.offset as usize;
        let size = self
            .block_metas
            .get(idx + 1)
            .map(|meta| meta.offset as usize)
            .unwrap_or(self.block_meta_offset)
            - start_at;

        Ok(Arc::new(Block::decode(&self.file.read(start_at, size)?)?))
    }
}

pub(crate) struct SSTableBuilder {
    block_metas: Vec<BlockMeta>,
    block_builder: BlockBuilder,
    first_key: Vec<u8>,
    last_key: Vec<u8>,
    key_hashes: Vec<u32>,
    data: Vec<u8>,
    max_block_size: usize,
}

impl SSTableBuilder {
    pub fn new(max_block_size: usize) -> Self {
        Self {
            block_metas: Vec::new(),
            block_builder: BlockBuilder::new(max_block_size),
            first_key: Vec::new(),
            last_key: Vec::new(),
            key_hashes: Vec::new(),
            data: Vec::new(),
            max_block_size,
        }
    }

    pub fn add(&mut self, key: &[u8], value: &[u8]) {
        if !self.block_builder.add(key, value) {
            self.rotate_block_builder();
            self.block_builder.add(key, value);
        }

        if self.first_key.is_empty() {
            self.first_key = key.to_vec();
        }
        self.last_key = key.to_vec();
        self.key_hashes.push(hash_key(key));
    }

    pub fn build(mut self, id: usize, path: impl AsRef<Path>) -> Result<SSTable> {
        if !self.block_builder.is_empty() {
            self.rotate_block_builder();
        }

        let mut buf = Vec::new();
        buf.extend_from_slice(&self.data.as_slice());

        let meta_offset = u32::try_from(buf.len()).context("meta offset must fit in u32")?;
        for meta in &self.block_metas {
            meta.encode(&mut buf)?;
        }
        buf.put_u32(meta_offset);

        let bloom_offset = u32::try_from(buf.len()).context("bloom offset must fit in u32")?;
        let bloom = Bloom::build(self.key_hashes);
        bloom.encode(&mut buf);
        buf.put_u32(bloom_offset);

        let first_key = self
            .block_metas
            .first()
            .expect("at least 1 block must exist")
            .first_key()
            .to_vec();
        let last_key = self
            .block_metas
            .last()
            .expect("at least 1 block must exist")
            .last_key()
            .to_vec();

        let sst_file = SSTableFile::create_and_write(path, buf)?;

        Ok(SSTable {
            id,
            file: sst_file,
            block_metas: self.block_metas,
            block_meta_offset: meta_offset as usize,
            first_key,
            last_key,
            bloom,
        })
    }
    fn rotate_block_builder(&mut self) {
        let full_block_builder = std::mem::replace(
            &mut self.block_builder,
            BlockBuilder::new(self.max_block_size),
        );
        let block = Arc::new(full_block_builder.build());

        let offset = u32::try_from(self.data.len()).expect("data length must not exceed u32");
        self.data.extend(block.encode());

        let mut iter = BlockIterator::new(block);
        let first_key = iter.key().to_vec();
        iter.seek_to_end();
        let last_key = iter.key().to_vec();

        let meta = BlockMeta::new(offset, first_key, last_key);
        self.block_metas.push(meta);
        self.first_key.clear();
    }
}

pub(crate) struct SSTableIterator {
    table: Arc<SSTable>,
    block_iter: BlockIterator,
    block_idx: usize,
}

impl SSTableIterator {
    pub fn create(table: Arc<SSTable>) -> Result<Self> {
        let block_idx = 0;
        let block_iter = BlockIterator::new(table.get_block_by_idx(block_idx)?);
        Ok(Self {
            table,
            block_iter,
            block_idx,
        })
    }

    pub fn create_and_seek_key(table: Arc<SSTable>, key: &[u8]) -> Result<Self> {
        let block_idx = table.get_block_idx_for_key(key);
        let block_iter = BlockIterator::create_and_seek_to(table.get_block_by_idx(block_idx)?, key);
        Ok(Self {
            table,
            block_iter,
            block_idx,
        })
    }
}

impl Iterator for SSTableIterator {
    fn is_valid(&self) -> bool {
        self.block_iter.is_valid()
    }

    fn key(&self) -> &[u8] {
        self.block_iter.key()
    }

    fn value(&self) -> &[u8] {
        self.block_iter.value()
    }

    fn next(&mut self) -> Result<()> {
        self.block_iter.next();
        if self.block_iter.is_valid() {
            return Ok(());
        }

        let next_idx = self.block_idx + 1;
        if next_idx >= self.table.block_metas.len() {
            return Ok(());
        }

        self.block_idx = next_idx;
        self.block_iter = BlockIterator::new(self.table.get_block_by_idx(self.block_idx)?);
        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use tempfile::tempdir;

    fn entires() -> Vec<(Vec<u8>, Vec<u8>)> {
        (0..10)
            .map(|i| {
                (
                    format!("key-{:02}", i).into_bytes(),
                    format!("value-{:02}", i).into_bytes(),
                )
            })
            .collect()
    }

    #[test]
    fn sstable_iterator_create_iterates_all_entries() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("sstable");

        let entries = entires();

        let mut builder = SSTableBuilder::new(80);
        for (key, value) in &entries {
            builder.add(key, value);
        }

        let table = Arc::new(builder.build(0, &path).unwrap());
        assert!(table.block_metas.len() >= 2);

        let mut iter = SSTableIterator::create(table.clone()).unwrap();

        for (key, value) in &entries {
            assert!(table.may_contain(key));
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_slice());
            assert_eq!(iter.value(), value.as_slice());
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }

    #[test]
    fn sstable_iterator_create_and_seek_key_iterates_to_end() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("sstable");

        let entries = entires();

        let mut builder = SSTableBuilder::new(80);
        for (key, value) in &entries {
            builder.add(key, value);
        }

        let table = Arc::new(builder.build(0, &path).unwrap());
        assert!(table.block_metas.len() >= 2);

        let mut iter = SSTableIterator::create_and_seek_key(table.clone(), b"key-05").unwrap();

        for (key, value) in &entries[5..] {
            assert!(table.may_contain(key));
            assert!(iter.is_valid());
            assert_eq!(iter.key(), key.as_slice());
            assert_eq!(iter.value(), value.as_slice());
            iter.next().unwrap();
        }
        assert!(!iter.is_valid());
    }
}
