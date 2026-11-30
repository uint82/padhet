use std::io::{Read, Write};

use super::super::WriteError;
use super::super::metadata::Metadata;
use super::{FILE_METADATA, Writer};

impl<W: Write> Writer<W> {
    /// Adds a regular file by reading exactly `size` bytes from `reader`.
    ///
    /// Memory use is bounded by the block size. A short read returns
    /// `WriteError::Io`; discard the writer after any error.
    pub fn add_file_from_reader<R: Read>(
        &mut self,
        path: &str,
        size: u64,
        reader: R,
    ) -> Result<(), WriteError> {
        self.add_file_from_reader_with_metadata(path, size, reader, FILE_METADATA)
    }

    /// Adds a regular file with explicit metadata by reading exactly `size`
    /// bytes from `reader`. Memory use is bounded by the block size.
    pub fn add_file_from_reader_with_metadata<R: Read>(
        &mut self,
        path: &str,
        size: u64,
        mut reader: R,
        metadata: Metadata,
    ) -> Result<(), WriteError> {
        let entry_id = self.begin_file(path, size, metadata)?;
        self.write_reader_data(entry_id, size, &mut reader)
    }

    fn write_reader_data<R: Read>(
        &mut self,
        entry_id: u32,
        size: u64,
        reader: &mut R,
    ) -> Result<(), WriteError> {
        let block_size = u64::from(self.options.block_size);
        let mut buffer = vec![0; size.min(block_size) as usize];
        let mut remaining = size;
        while remaining > 0 {
            let len = remaining.min(block_size) as usize;
            reader.read_exact(&mut buffer[..len])?;
            remaining -= len as u64;
            self.write_block(entry_id, &buffer[..len], remaining == 0)?;
        }
        Ok(())
    }
}
