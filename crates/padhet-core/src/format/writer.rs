use std::borrow::Cow;
use std::io::Write;

use super::crc32c::{crc32c, crc32c_parts};
use super::index::{ENTRY_TYPE_DIRECTORY, ENTRY_TYPE_FILE, EntryRecord, Extent, Index};
use super::{
    ARCHIVE_HEADER_LEN, BLOCK_FLAG_LAST, BLOCK_HEADER_LEN, BLOCK_TYPE_DATA, FILTER_NONE,
    FOOTER_LEN, FORMAT_MAJOR, FORMAT_MINOR, INDEX_CODEC, INDEX_HEADER_LEN, MAGIC, MAX_BLOCK_SIZE,
    MAX_PATH_LEN, METADATA_VERSION, PREAMBLE_LEN, STORE_CODEC, WriteError,
};
use crate::Codec;
use crate::codec::block;

const FILE_MODE: u32 = 0o644;
const DIRECTORY_MODE: u32 = 0o755;

/// Configuration for a new archive.
pub struct WriteOptions {
    /// Random UUIDv4 bytes. The writer stores them as given.
    pub archive_id: [u8; 16],
    /// Creation time in milliseconds since the Unix epoch.
    pub created_unix_ms: i64,
    /// Uncompressed target size for each block.
    pub block_size: u32,
    /// Codec for data blocks. Incompressible blocks fall back to store.
    pub codec: Codec,
}

/// Streams a `.pdh` archive to a writer.
///
/// The preamble and header are written by `new`, data blocks as entries are
/// added, and the index and footer by `finish`. Dropping the writer without
/// calling `finish` leaves a truncated archive.
///
/// Paths are stored as given; the caller is responsible for relative UTF-8
/// paths in NFC form. Metadata is not preserved yet: files use mode 0644,
/// directories 0755, uid and gid are unknown, and mtimes are zero.
pub struct Writer<W: Write> {
    writer: W,
    options: WriteOptions,
    offset: u64,
    index: Index,
    block_count: u32,
}

impl<W: Write> Writer<W> {
    /// Writes the preamble and archive header.
    pub fn new(writer: W, options: WriteOptions) -> Result<Self, WriteError> {
        if options.block_size == 0 || options.block_size > MAX_BLOCK_SIZE {
            return Err(WriteError::InvalidBlockSize(options.block_size));
        }
        let mut writer = Self {
            writer,
            options,
            offset: 0,
            index: Index::default(),
            block_count: 0,
        };
        writer.write_preamble()?;
        Ok(writer)
    }

    /// Adds a regular file, splitting its data into blocks.
    pub fn add_file(&mut self, path: &str, data: &[u8]) -> Result<(), WriteError> {
        validate_path(path)?;
        let entry_id = self.next_entry_id()?;
        let extents = self.reserve_extents(data.len())?;
        self.index.add(EntryRecord {
            entry_id,
            entry_type: ENTRY_TYPE_FILE,
            mode: FILE_MODE,
            path,
            size: data.len() as u64,
            extents: &extents,
        })?;
        self.write_blocks(entry_id, data)
    }

    /// Adds a directory entry.
    pub fn add_directory(&mut self, path: &str) -> Result<(), WriteError> {
        validate_path(path)?;
        let entry_id = self.next_entry_id()?;
        self.index.add(EntryRecord {
            entry_id,
            entry_type: ENTRY_TYPE_DIRECTORY,
            mode: DIRECTORY_MODE,
            path,
            size: 0,
            extents: &[],
        })
    }

    /// Writes the index and footer, flushes, and returns the underlying writer.
    pub fn finish(mut self) -> Result<W, WriteError> {
        let index_offset = self.offset;
        let index_len =
            (INDEX_HEADER_LEN + self.index.records.len() + self.index.strings.len()) as u64;
        let header = self.index.header();
        let index_crc = crc32c_parts(&[&header, &self.index.records, &self.index.strings]);
        self.index.write_to(&mut self.writer)?;
        self.offset += index_len;
        self.write_footer(index_offset, index_len, index_crc)?;
        self.writer.flush()?;
        Ok(self.writer)
    }

    fn write_preamble(&mut self) -> Result<(), WriteError> {
        let header = self.header_bytes();
        let mut preamble = [0; PREAMBLE_LEN];
        preamble[..8].copy_from_slice(&MAGIC);
        preamble[8..10].copy_from_slice(&FORMAT_MAJOR.to_le_bytes());
        preamble[10..12].copy_from_slice(&FORMAT_MINOR.to_le_bytes());
        preamble[20..24].copy_from_slice(&(header.len() as u32).to_le_bytes());
        preamble[24..28].copy_from_slice(&crc32c(&header).to_le_bytes());
        self.write_bytes(&preamble)?;
        self.write_bytes(&header)
    }

    fn header_bytes(&self) -> [u8; ARCHIVE_HEADER_LEN] {
        let mut header = [0; ARCHIVE_HEADER_LEN];
        header[..16].copy_from_slice(&self.options.archive_id);
        header[16..24].copy_from_slice(&self.options.created_unix_ms.to_le_bytes());
        header[24..28].copy_from_slice(&self.options.block_size.to_le_bytes());
        header[28] = self.options.codec.id();
        header[31] = METADATA_VERSION;
        header[32] = INDEX_CODEC;
        header
    }

    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), WriteError> {
        self.writer.write_all(bytes)?;
        self.offset += bytes.len() as u64;
        Ok(())
    }

    fn write_blocks(&mut self, entry_id: u32, data: &[u8]) -> Result<(), WriteError> {
        let block_size = self.options.block_size as usize;
        let block_count = data.len().div_ceil(block_size);
        for (index, chunk) in data.chunks(block_size).enumerate() {
            self.write_block(entry_id, chunk, index + 1 == block_count)?;
        }
        Ok(())
    }

    fn write_block(&mut self, entry_id: u32, raw: &[u8], is_last: bool) -> Result<(), WriteError> {
        let (codec_id, payload) = self.encode_block(raw);
        let header = block_header(entry_id, raw, codec_id, payload.len(), is_last);
        self.write_bytes(&header)?;
        self.write_bytes(payload.as_ref())
    }

    fn encode_block<'a>(&self, raw: &'a [u8]) -> (u8, Cow<'a, [u8]>) {
        if self.options.codec == Codec::Store {
            return (STORE_CODEC, Cow::Borrowed(raw));
        }
        let encoded = block::encode(raw, self.options.codec);
        if encoded.len() < raw.len() {
            (self.options.codec.id(), Cow::Owned(encoded))
        } else {
            (STORE_CODEC, Cow::Borrowed(raw))
        }
    }

    fn reserve_extents(&mut self, data_len: usize) -> Result<Vec<Extent>, WriteError> {
        let block_size = self.options.block_size as usize;
        let count = data_len.div_ceil(block_size);
        let count = u32::try_from(count).map_err(|_| WriteError::TooLarge("extent count"))?;
        let end = self
            .block_count
            .checked_add(count)
            .ok_or(WriteError::TooLarge("block count"))?;
        let mut extents = Vec::with_capacity(count as usize);
        for index in 0..count {
            let remaining = data_len - index as usize * block_size;
            extents.push(Extent {
                block_id: self.block_count + index,
                offset: 0,
                len: remaining.min(block_size) as u32,
            });
        }
        self.block_count = end;
        Ok(extents)
    }

    fn next_entry_id(&self) -> Result<u32, WriteError> {
        self.index
            .entry_count
            .checked_add(1)
            .ok_or(WriteError::TooLarge("entry count"))
    }

    fn write_footer(
        &mut self,
        index_offset: u64,
        index_len: u64,
        index_crc: u32,
    ) -> Result<(), WriteError> {
        let mut footer = [0; FOOTER_LEN];
        footer[..8].copy_from_slice(&index_offset.to_le_bytes());
        footer[8..16].copy_from_slice(&index_len.to_le_bytes());
        footer[16..24].copy_from_slice(&u64::from(self.index.entry_count).to_le_bytes());
        footer[24..28].copy_from_slice(&index_crc.to_le_bytes());
        let footer_crc = crc32c(&footer[..28]);
        footer[28..32].copy_from_slice(&footer_crc.to_le_bytes());
        footer[32..].copy_from_slice(&MAGIC);
        self.write_bytes(&footer)
    }
}

fn validate_path(path: &str) -> Result<(), WriteError> {
    if path.is_empty() {
        return Err(WriteError::EmptyPath);
    }
    if path.len() > MAX_PATH_LEN {
        return Err(WriteError::PathTooLong(path.len()));
    }
    Ok(())
}

fn block_header(
    entry_id: u32,
    raw: &[u8],
    codec_id: u8,
    stored_len: usize,
    is_last: bool,
) -> [u8; BLOCK_HEADER_LEN] {
    let mut header = [0; BLOCK_HEADER_LEN];
    header[0] = BLOCK_TYPE_DATA;
    header[1] = codec_id;
    header[2] = FILTER_NONE;
    header[3] = if is_last { BLOCK_FLAG_LAST } else { 0 };
    header[4..8].copy_from_slice(&entry_id.to_le_bytes());
    header[8..12].copy_from_slice(&(raw.len() as u32).to_le_bytes());
    header[12..16].copy_from_slice(&(stored_len as u32).to_le_bytes());
    header[16..20].copy_from_slice(&crc32c(raw).to_le_bytes());
    header
}

#[cfg(test)]
mod tests;
