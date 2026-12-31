use std::{
    fs,
    os::unix::fs::{FileExt, MetadataExt},
    path::Path,
};

use anyhow::{Context, Result};

pub(crate) struct SSTableFile {
    file: fs::File,
    size: usize,
}

impl SSTableFile {
    pub fn create_and_write(path: impl AsRef<Path>, buf: Vec<u8>) -> Result<Self> {
        fs::write(&path, &buf).context("Failed to write to file")?;
        Ok(Self {
            file: fs::OpenOptions::new()
                .read(true)
                .write(false)
                .open(path)
                .context("failed to open file")?,
            size: buf.len(),
        })
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let file = fs::OpenOptions::new()
            .read(true)
            .write(false)
            .open(path)
            .context("failed to open file")?;
        let size = file
            .metadata()
            .context("failed to get file metadata")?
            .size() as usize;

        Ok(Self { file, size })
    }

    pub fn read(&self, offset: usize, size: usize) -> Result<Vec<u8>> {
        let mut data = vec![0u8; size as usize];
        self.file
            .read_exact_at(data.as_mut_slice(), offset as u64)
            .context("Failed to read data")?;
        Ok(data)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn create_write_and_read_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("sstable-file");
        let contents = b"hello, sstable".to_vec();

        let file = SSTableFile::create_and_write(&path, contents.clone()).unwrap();

        assert_eq!(file.size, contents.len());
        assert_eq!(file.read(0, contents.len()).unwrap(), contents);
    }
}
