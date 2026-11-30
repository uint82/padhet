use std::borrow::Cow;
use std::io::Write;

use super::crc32c::{crc32c, crc32c_parts};
use super::index::{ENTRY_TYPE_DIRECTORY, ENTRY_TYPE_FILE, EntryRecord, Extent, Index};
use super::metadata::{Metadata, UNKNOWN_ID};
use super::{
    ARCHIVE_HEADER_LEN, BLOCK_FLAG_LAST, BLOCK_HEADER_LEN, BLOCK_TYPE_DATA, FILTER_NONE,
    FOOTER_LEN, FORMAT_MAJOR, FORMAT_MINOR, INDEX_CODEC, INDEX_HEADER_LEN, MAGIC, MAX_BLOCK_SIZE,
    MAX_PATH_LEN, METADATA_VERSION, PREAMBLE_LEN, STORE_CODEC, WriteError,
};
use crate::Codec;
use crate::codec::block;

mod link;
mod stream;

const FILE_MODE: u32 = 0o644;
const DIRECTORY_MODE: u32 = 0o755;
const FILE_METADATA: Metadata = Metadata {
    mode: FILE_MODE,
    uid: None,
    gid: None,
    mtime_ms: 0,
};
const DIRECTORY_METADATA: Metadata = Metadata {
    mode: DIRECTORY_MODE,
    uid: None,
    gid: None,
    mtime_ms: 0,
};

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
/// paths in NFC form. The convenience methods use mode 0644 for files, 0755
/// for directories, unknown owners, and a zero mtime. Use the metadata
/// variants to store other values.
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

    /// Adds a regular file with default metadata.
    pub fn add_file(&mut self, path: &str, data: &[u8]) -> Result<(), WriteError> {
        self.add_file_with_metadata(path, data, FILE_METADATA)
    }

    /// Adds a regular file with explicit metadata, splitting its data into blocks.
    pub fn add_file_with_metadata(
        &mut self,
        path: &str,
        data: &[u8],
        metadata: Metadata,
    ) -> Result<(), WriteError> {
        let entry_id = self.begin_file(path, data.len() as u64, metadata)?;
        self.write_file_data(entry_id, data)
    }

    /// Adds a directory with default metadata.
    pub fn add_directory(&mut self, path: &str) -> Result<(), WriteError> {
        self.add_directory_with_metadata(path, DIRECTORY_METADATA)
    }

    /// Adds a directory with explicit metadata.
    pub fn add_directory_with_metadata(
        &mut self,
        path: &str,
        metadata: Metadata,
    ) -> Result<(), WriteError> {
        validate_path(path)?;
        validate_metadata(metadata)?;
        self.index.add(EntryRecord {
            entry_type: ENTRY_TYPE_DIRECTORY,
            metadata,
            path,
            size: 0,
            link_target: None,
            extents: &[],
        })?;
        Ok(())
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

    fn begin_file(&mut self, path: &str, size: u64, metadata: Metadata) -> Result<u32, WriteError> {
        validate_path(path)?;
        validate_metadata(metadata)?;
        let extents = self.reserve_extents(size)?;
        self.index.add(EntryRecord {
            entry_type: ENTRY_TYPE_FILE,
            metadata,
            path,
            size,
            link_target: None,
            extents: &extents,
        })
    }

    fn write_file_data(&mut self, entry_id: u32, data: &[u8]) -> Result<(), WriteError> {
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

    fn reserve_extents(&mut self, data_len: u64) -> Result<Vec<Extent>, WriteError> {
        let block_size = u64::from(self.options.block_size);
        let count = data_len.div_ceil(block_size);
        let count = u32::try_from(count).map_err(|_| WriteError::TooLarge("extent count"))?;
        let end = self
            .block_count
            .checked_add(count)
            .ok_or(WriteError::TooLarge("block count"))?;
        let mut extents = Vec::with_capacity(count as usize);
        for index in 0..count {
            let remaining = data_len - u64::from(index) * block_size;
            extents.push(Extent {
                block_id: self.block_count + index,
                offset: 0,
                len: remaining.min(block_size) as u32,
            });
        }
        self.block_count = end;
        Ok(extents)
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

pub(super) fn validate_metadata(metadata: Metadata) -> Result<(), WriteError> {
    for (field, id) in [("uid", metadata.uid), ("gid", metadata.gid)] {
        if id == Some(UNKNOWN_ID) {
            return Err(WriteError::InvalidMetadata(field));
        }
    }
    Ok(())
}

pub(super) fn validate_path(path: &str) -> Result<(), WriteError> {
    validate_text(path, WriteError::EmptyPath, WriteError::PathTooLong)
}

pub(super) fn validate_link(target: &str) -> Result<(), WriteError> {
    validate_text(target, WriteError::EmptyLink, WriteError::LinkTooLong)
}

fn validate_text(
    value: &str,
    empty: WriteError,
    too_long: fn(usize) -> WriteError,
) -> Result<(), WriteError> {
    if value.is_empty() {
        return Err(empty);
    }
    if value.len() > MAX_PATH_LEN {
        return Err(too_long(value.len()));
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
