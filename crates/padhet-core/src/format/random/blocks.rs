use std::collections::HashSet;
use std::io::{Read, Seek};

use super::super::read_error::ReadError;
use super::RandomAccessReader;

#[derive(Debug, Clone, Copy)]
pub(super) struct BlockInfo {
    pub(super) offset: u64,
    pub(super) raw_len: u32,
    pub(super) stored_len: u32,
}

impl<R: Read + Seek> RandomAccessReader<R> {
    pub(super) fn entry_stored_len(&self, index: usize) -> Result<u64, ReadError> {
        let mut seen = HashSet::new();
        let mut total = 0u64;
        for extent in &self.entries[index].extents {
            if !seen.insert(extent.block_id) {
                continue;
            }
            let info = self.block_info(extent.block_id)?;
            total = total
                .checked_add(u64::from(info.stored_len))
                .ok_or(ReadError::TooLarge("entry stored size"))?;
        }
        Ok(total)
    }
}
