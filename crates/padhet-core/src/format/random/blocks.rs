use std::collections::HashSet;
use std::io::{Read, Seek};

use super::super::read_error::ReadError;
use super::{EntryStats, RandomAccessReader};

#[derive(Debug, Clone, Copy)]
pub(super) struct BlockInfo {
    pub(super) offset: u64,
    pub(super) raw_len: u32,
    pub(super) stored_len: u32,
}

impl<R: Read + Seek> RandomAccessReader<R> {
    /// Returns the payload bytes and block count used by the entry at `index`.
    ///
    /// The first call scans block headers. Entries without extents return zero.
    pub fn entry_stats(&mut self, index: usize) -> Result<EntryStats, ReadError> {
        let entry = self
            .entries
            .get(index)
            .ok_or(ReadError::Invalid("entry index", index as u64))?;
        if entry.extents.is_empty() {
            return Ok(EntryStats::default());
        }

        self.ensure_blocks()?;
        let mut seen = HashSet::new();
        let mut stats = EntryStats::default();
        for extent in &self.entries[index].extents {
            if !seen.insert(extent.block_id) {
                continue;
            }
            let info = self.block_info(extent.block_id)?;
            stats.stored_bytes = stats
                .stored_bytes
                .checked_add(u64::from(info.stored_len))
                .ok_or(ReadError::TooLarge("entry stored size"))?;
            stats.blocks += 1;
        }
        Ok(stats)
    }
}
