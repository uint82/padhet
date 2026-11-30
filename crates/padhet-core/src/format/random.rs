use std::io::{BufReader, Read, Seek, SeekFrom};

use super::crc32c::crc32c;
use super::index::{
    ENTRY_TYPE_BLOCK_DEVICE, ENTRY_TYPE_CHAR_DEVICE, ENTRY_TYPE_DIRECTORY, ENTRY_TYPE_FIFO,
    ENTRY_TYPE_FILE, ENTRY_TYPE_HARDLINK, ENTRY_TYPE_SOCKET, ENTRY_TYPE_SYMLINK, Extent,
};
use super::limits::ReadLimits;
use super::metadata::Metadata;
use super::read_error::ReadError;
use super::reader::decode_payload;
use super::reader::parse::{BlockHeader, read_header};
use super::{
    ArchiveHeader, BLOCK_HEADER_LEN, BLOCK_TYPE_DATA, BLOCK_TYPE_PADDING, FOOTER_LEN, INDEX_CODEC,
};
use blocks::BlockInfo;
use parse::{Footer, parse_footer, parse_index};

mod blocks;
mod parse;
mod record;

#[cfg(test)]
mod tests;

/// Kind of filesystem object stored in an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryType {
    /// Regular file.
    File,
    /// Directory.
    Directory,
    /// Symbolic link.
    Symlink,
    /// Hard link.
    Hardlink,
    /// Named pipe.
    Fifo,
    /// Unix domain socket.
    Socket,
    /// Block device.
    BlockDevice,
    /// Character device.
    CharDevice,
}

impl EntryType {
    fn from_id(id: u8) -> Option<Self> {
        match id {
            ENTRY_TYPE_FILE => Some(Self::File),
            ENTRY_TYPE_DIRECTORY => Some(Self::Directory),
            ENTRY_TYPE_SYMLINK => Some(Self::Symlink),
            ENTRY_TYPE_HARDLINK => Some(Self::Hardlink),
            ENTRY_TYPE_FIFO => Some(Self::Fifo),
            ENTRY_TYPE_SOCKET => Some(Self::Socket),
            ENTRY_TYPE_BLOCK_DEVICE => Some(Self::BlockDevice),
            ENTRY_TYPE_CHAR_DEVICE => Some(Self::CharDevice),
            _ => None,
        }
    }
}

/// One entry from the archive index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Identifier referenced by data block headers.
    pub id: u32,
    /// Kind of filesystem object.
    pub entry_type: EntryType,
    /// Portable metadata stored with the entry.
    pub metadata: Metadata,
    /// Logical size in bytes.
    pub size: u64,
    /// Path relative to the archive root.
    pub path: String,
    /// Target of a symbolic or hard link.
    pub link_target: Option<String>,
    extents: Vec<Extent>,
}

/// Payload bytes and block count for one entry.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EntryStats {
    /// Stored payload bytes, excluding block headers.
    pub stored_bytes: u64,
    /// Number of distinct data blocks the entry references.
    pub blocks: u32,
}

/// Reads individual entries from a seekable `.pdh` archive.
///
/// Opening reads the header, footer, and entry index. Block headers are
/// scanned on the first `read_entry` call, so listing entries does not walk
/// the data blocks.
pub struct RandomAccessReader<R: Read + Seek> {
    reader: BufReader<R>,
    header: ArchiveHeader,
    blocks_start: u64,
    index_offset: u64,
    entries: Vec<Entry>,
    blocks: Option<Vec<Option<BlockInfo>>>,
    limits: ReadLimits,
}

impl<R: Read + Seek> RandomAccessReader<R> {
    /// Opens an archive from the start of a seekable reader.
    pub fn new(reader: R) -> Result<Self, ReadError> {
        Self::with_limits(reader, ReadLimits::default())
    }

    /// Opens an archive with explicit read limits.
    pub fn with_limits(reader: R, limits: ReadLimits) -> Result<Self, ReadError> {
        let mut reader = BufReader::new(reader);
        reader.seek(SeekFrom::Start(0))?;
        let header = read_header(&mut reader)?;
        let blocks_start = reader.stream_position()?;
        let file_len = reader.seek(SeekFrom::End(0))?;
        let footer_offset = file_len
            .checked_sub(FOOTER_LEN as u64)
            .ok_or(ReadError::Invalid("archive length", file_len))?;
        if footer_offset < blocks_start {
            return Err(ReadError::Invalid("archive length", file_len));
        }
        let footer = read_footer(&mut reader, footer_offset)?;
        validate_index_bounds(&footer, blocks_start, footer_offset)?;
        if header.index_codec != INDEX_CODEC {
            return Err(ReadError::Unsupported("index codec"));
        }
        let index_len =
            usize::try_from(footer.index_len).map_err(|_| ReadError::TooLarge("index length"))?;
        let mut index = vec![0; index_len];
        reader.seek(SeekFrom::Start(footer.index_offset))?;
        reader.read_exact(&mut index)?;
        let actual = crc32c(&index);
        if actual != footer.index_crc {
            return Err(ReadError::CrcMismatch("index", footer.index_crc, actual));
        }
        let entries = parse_index(&index, footer.entry_count)?;
        Ok(Self {
            reader,
            header,
            blocks_start,
            index_offset: footer.index_offset,
            entries,
            blocks: None,
            limits,
        })
    }

    /// Returns the parsed archive header.
    pub fn header(&self) -> &ArchiveHeader {
        &self.header
    }

    /// Returns every entry in index order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Returns the position of the first entry with this path.
    pub fn entry_index(&self, path: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.path == path)
    }

    /// Returns the stored bytes used by the entry at `index`.
    ///
    /// The first call scans block headers. Entries without extents return zero.
    pub(crate) fn stored_len(&mut self, index: usize) -> Result<u64, ReadError> {
        self.entry_stats(index).map(|stats| stats.stored_bytes)
    }

    /// Reads the data of the entry at `index`.
    ///
    /// Directories return an empty buffer. Symlinks and hardlinks expose
    /// their target through `Entry::link_target` and return `Unsupported`
    /// when read. Devices, sockets, and FIFOs also return `Unsupported`.
    pub fn read_entry(&mut self, index: usize) -> Result<Vec<u8>, ReadError> {
        let entry = self
            .entries
            .get(index)
            .ok_or(ReadError::Invalid("entry index", index as u64))?;
        match entry.entry_type {
            EntryType::Directory => return Ok(Vec::new()),
            EntryType::File => {}
            _ => return Err(ReadError::Unsupported("entry data")),
        }
        if entry.extents.is_empty() {
            return Ok(Vec::new());
        }
        let size = entry.size;
        let stored = self.entry_stats(index)?.stored_bytes;
        self.limits.check_entry(size, stored)?;
        let mut data = Vec::new();
        let mut cached_id = None;
        let mut cached_block = Vec::new();
        for extent_index in 0..self.entries[index].extents.len() {
            let extent = self.entries[index].extents[extent_index];
            if cached_id != Some(extent.block_id) {
                cached_id = Some(extent.block_id);
                cached_block = self.read_block(extent.block_id)?;
            }
            let start = extent.offset as usize;
            let end = start
                .checked_add(extent.len as usize)
                .ok_or(ReadError::Invalid("extent length", u64::from(extent.len)))?;
            let bytes = cached_block
                .get(start..end)
                .ok_or(ReadError::Invalid("extent length", u64::from(extent.len)))?;
            data.extend_from_slice(bytes);
        }
        if data.len() as u64 != size {
            return Err(ReadError::Invalid("entry size", data.len() as u64));
        }
        Ok(data)
    }

    fn ensure_blocks(&mut self) -> Result<(), ReadError> {
        if self.blocks.is_none() {
            self.blocks = Some(self.scan_blocks()?);
        }
        Ok(())
    }

    fn scan_blocks(&mut self) -> Result<Vec<Option<BlockInfo>>, ReadError> {
        let mut blocks = Vec::new();
        let mut offset = self.blocks_start;
        while offset < self.index_offset {
            self.reader.seek(SeekFrom::Start(offset))?;
            let mut bytes = [0; BLOCK_HEADER_LEN];
            self.reader.read_exact(&mut bytes)?;
            let header = BlockHeader::parse(&bytes)?;
            let info = match header.block_type {
                BLOCK_TYPE_DATA => Some(BlockInfo {
                    offset,
                    raw_len: header.raw_len,
                    stored_len: header.stored_len,
                }),
                BLOCK_TYPE_PADDING => None,
                _ => return Err(ReadError::Unsupported("recovery blocks")),
            };
            blocks.push(info);
            offset = offset
                .checked_add(BLOCK_HEADER_LEN as u64 + u64::from(header.stored_len))
                .ok_or(ReadError::TooLarge("block length"))?;
            if offset > self.index_offset {
                return Err(ReadError::Invalid(
                    "block length",
                    u64::from(header.stored_len),
                ));
            }
        }
        if offset != self.index_offset {
            return Err(ReadError::Invalid("index offset", self.index_offset));
        }
        Ok(blocks)
    }

    fn read_block(&mut self, block_id: u32) -> Result<Vec<u8>, ReadError> {
        let info = self.block_info(block_id)?;
        self.reader.seek(SeekFrom::Start(info.offset))?;
        let mut bytes = [0; BLOCK_HEADER_LEN];
        self.reader.read_exact(&mut bytes)?;
        let header = BlockHeader::parse(&bytes)?;
        if header.block_type != BLOCK_TYPE_DATA || header.raw_len != info.raw_len {
            return Err(ReadError::Invalid("block header", info.offset));
        }
        let mut payload = vec![0; header.stored_len as usize];
        self.reader.read_exact(&mut payload)?;
        decode_payload(payload, &header)
    }

    fn block_info(&self, block_id: u32) -> Result<BlockInfo, ReadError> {
        let blocks = self
            .blocks
            .as_ref()
            .ok_or(ReadError::Invalid("block table", 0))?;
        blocks
            .get(block_id as usize)
            .copied()
            .flatten()
            .ok_or(ReadError::Invalid("extent block", u64::from(block_id)))
    }
}

fn read_footer<R: Read + Seek>(
    reader: &mut BufReader<R>,
    offset: u64,
) -> Result<Footer, ReadError> {
    reader.seek(SeekFrom::Start(offset))?;
    let mut bytes = [0; FOOTER_LEN];
    reader.read_exact(&mut bytes)?;
    parse_footer(&bytes)
}

fn validate_index_bounds(
    footer: &Footer,
    blocks_start: u64,
    footer_offset: u64,
) -> Result<(), ReadError> {
    if footer.index_offset < blocks_start {
        return Err(ReadError::Invalid("index offset", footer.index_offset));
    }
    let end = footer
        .index_offset
        .checked_add(footer.index_len)
        .ok_or(ReadError::TooLarge("index length"))?;
    if end != footer_offset {
        return Err(ReadError::Invalid("index length", footer.index_len));
    }
    Ok(())
}
