use std::io::{self, Write};

use super::metadata::{Metadata, UNKNOWN_ID};
use super::{INDEX_HEADER_LEN, INDEX_MAGIC, WriteError};

pub(crate) const ENTRY_TYPE_FILE: u8 = 0;
pub(crate) const ENTRY_TYPE_DIRECTORY: u8 = 1;
pub(crate) const ENTRY_TYPE_SYMLINK: u8 = 2;
pub(crate) const ENTRY_TYPE_HARDLINK: u8 = 3;
pub(crate) const ENTRY_TYPE_FIFO: u8 = 4;
pub(crate) const ENTRY_TYPE_SOCKET: u8 = 5;
pub(crate) const ENTRY_TYPE_BLOCK_DEVICE: u8 = 6;
pub(crate) const ENTRY_TYPE_CHAR_DEVICE: u8 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Extent {
    pub(crate) block_id: u32,
    pub(crate) offset: u32,
    pub(crate) len: u32,
}

pub(crate) struct EntryRecord<'a> {
    pub(crate) entry_type: u8,
    pub(crate) metadata: Metadata,
    pub(crate) path: &'a str,
    pub(crate) size: u64,
    pub(crate) link_target: Option<&'a str>,
    pub(crate) extents: &'a [Extent],
}

#[derive(Default)]
pub(crate) struct Index {
    pub(crate) records: Vec<u8>,
    pub(crate) strings: Vec<u8>,
    pub(crate) entry_count: u32,
}

impl Index {
    pub(crate) fn add(&mut self, entry: EntryRecord<'_>) -> Result<u32, WriteError> {
        let (path_off, path_len) = self.append_string(entry.path)?;
        let (link_off, link_len) = match entry.link_target {
            Some(target) => self.append_string(target)?,
            None => (0, 0),
        };
        let extent_count = entry.extents.len() as u32;
        let entry_id = self
            .entry_count
            .checked_add(1)
            .ok_or(WriteError::TooLarge("entry count"))?;

        self.records.extend_from_slice(&entry_id.to_le_bytes());
        self.records.push(entry.entry_type);
        self.records.push(0);
        self.records
            .extend_from_slice(&entry.metadata.mode.to_le_bytes());
        self.records
            .extend_from_slice(&entry.metadata.uid.unwrap_or(UNKNOWN_ID).to_le_bytes());
        self.records
            .extend_from_slice(&entry.metadata.gid.unwrap_or(UNKNOWN_ID).to_le_bytes());
        self.records
            .extend_from_slice(&entry.metadata.mtime_ms.to_le_bytes());
        self.records.extend_from_slice(&entry.size.to_le_bytes());
        self.records.extend_from_slice(&path_off.to_le_bytes());
        self.records.extend_from_slice(&path_len.to_le_bytes());
        self.records.extend_from_slice(&link_off.to_le_bytes());
        self.records.extend_from_slice(&link_len.to_le_bytes());
        self.records.extend_from_slice(&extent_count.to_le_bytes());
        self.records.extend_from_slice(&0u32.to_le_bytes());
        for extent in entry.extents {
            self.records
                .extend_from_slice(&extent.block_id.to_le_bytes());
            self.records.extend_from_slice(&extent.offset.to_le_bytes());
            self.records.extend_from_slice(&extent.len.to_le_bytes());
        }
        self.entry_count = entry_id;
        Ok(entry_id)
    }

    pub(crate) fn write_to<W: Write>(&self, writer: &mut W) -> io::Result<()> {
        writer.write_all(&self.header())?;
        writer.write_all(&self.records)?;
        writer.write_all(&self.strings)
    }

    pub(crate) fn header(&self) -> [u8; INDEX_HEADER_LEN] {
        let mut header = [0; INDEX_HEADER_LEN];
        header[..4].copy_from_slice(&INDEX_MAGIC);
        header[8..16].copy_from_slice(&u64::from(self.entry_count).to_le_bytes());
        header[16..24].copy_from_slice(&(self.records.len() as u64).to_le_bytes());
        header[24..32].copy_from_slice(&(self.strings.len() as u64).to_le_bytes());
        header
    }

    fn append_string(&mut self, path: &str) -> Result<(u32, u32), WriteError> {
        let offset =
            u32::try_from(self.strings.len()).map_err(|_| WriteError::TooLarge("string table"))?;
        let end = self
            .strings
            .len()
            .checked_add(path.len())
            .ok_or(WriteError::TooLarge("string table"))?;
        if end > u32::MAX as usize {
            return Err(WriteError::TooLarge("string table"));
        }
        let len = path.len() as u32;
        self.strings.extend_from_slice(path.as_bytes());
        Ok((offset, len))
    }
}
