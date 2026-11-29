use std::io::{BufReader, Read};

use super::crc32c::{Crc32c, crc32c};
use super::read_error::ReadError;
use super::{BLOCK_FLAG_LAST, BLOCK_HEADER_LEN, BLOCK_TYPE_DATA, BLOCK_TYPE_PADDING, INDEX_MAGIC};
use crate::Codec;
use crate::codec::block;
use parse::{BlockHeader, read_header, read_prefix, skip_with_crc};

pub(crate) mod parse;

const SKIP_CHUNK: usize = 8 * 1024;

/// Plaintext fields from the archive header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ArchiveHeader {
    /// Random UUIDv4 bytes from the writer.
    pub archive_id: [u8; 16],
    /// Creation time in milliseconds since the Unix epoch.
    pub created_unix_ms: i64,
    /// Uncompressed target size for each block.
    pub block_size: u32,
    /// Codec recorded as the archive default, or `None` when unsupported.
    pub default_codec: Option<Codec>,
    /// Filter used when a block does not override it.
    pub default_filter: u8,
    /// Mode specific level.
    pub default_level: u8,
    /// Metadata schema version.
    pub metadata_version: u8,
    /// Codec used for the trailing index.
    pub index_codec: u8,
}

/// One decoded data block.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Block {
    /// Entry that owns this block.
    pub entry_id: u32,
    /// True for the final block of an entry.
    pub is_last: bool,
    /// Decoded bytes after the inverse filter.
    pub data: Vec<u8>,
}

/// Streams data blocks from a `.pdh` archive.
///
/// `new` reads and validates the preamble and archive header. `next_block`
/// returns blocks until it reaches the trailing index, then returns `None`.
/// The index is not decoded here; entry metadata belongs to the next layer.
///
/// The reader only needs `Read`, so it works with files, pipes, and standard
/// input.
#[derive(Debug)]
pub struct Reader<R: Read> {
    reader: BufReader<R>,
    header: ArchiveHeader,
    done: bool,
}

impl<R: Read> Reader<R> {
    /// Reads and validates the preamble and archive header.
    pub fn new(reader: R) -> Result<Self, ReadError> {
        let mut reader = BufReader::new(reader);
        let header = read_header(&mut reader)?;
        Ok(Self {
            reader,
            header,
            done: false,
        })
    }

    /// Returns the parsed archive header.
    pub fn header(&self) -> &ArchiveHeader {
        &self.header
    }

    /// Returns the next data block, or `None` at the trailing index.
    pub fn next_block(&mut self) -> Result<Option<Block>, ReadError> {
        if self.done {
            return Ok(None);
        }
        loop {
            let prefix = read_prefix(&mut self.reader)?;
            if prefix == INDEX_MAGIC {
                self.done = true;
                return Ok(None);
            }
            if let Some(block) = self.read_block(prefix)? {
                return Ok(Some(block));
            }
        }
    }

    fn read_block(&mut self, prefix: [u8; 4]) -> Result<Option<Block>, ReadError> {
        let mut bytes = [0; BLOCK_HEADER_LEN];
        bytes[..4].copy_from_slice(&prefix);
        self.reader.read_exact(&mut bytes[4..])?;
        let header = BlockHeader::parse(&bytes)?;
        match header.block_type {
            BLOCK_TYPE_DATA => self.read_data_block(&header).map(Some),
            BLOCK_TYPE_PADDING => {
                skip_with_crc(
                    &mut self.reader,
                    u64::from(header.stored_len),
                    &mut Crc32c::new(),
                )?;
                Ok(None)
            }
            _ => Err(ReadError::Unsupported("recovery blocks")),
        }
    }

    fn read_data_block(&mut self, header: &BlockHeader) -> Result<Block, ReadError> {
        let mut payload = vec![0; header.stored_len as usize];
        self.reader.read_exact(&mut payload)?;
        let data = decode_payload(payload, header)?;
        Ok(Block {
            entry_id: header.entry_id,
            is_last: header.flags & BLOCK_FLAG_LAST != 0,
            data,
        })
    }
}

pub(crate) fn decode_payload(payload: Vec<u8>, header: &BlockHeader) -> Result<Vec<u8>, ReadError> {
    let data = if header.codec == Codec::Store && payload.len() == header.raw_len as usize {
        payload
    } else {
        block::decode(&payload, header.raw_len as usize, header.codec).map_err(ReadError::Decode)?
    };
    let actual = crc32c(&data);
    if actual != header.payload_crc32c {
        return Err(ReadError::CrcMismatch(
            "block",
            header.payload_crc32c,
            actual,
        ));
    }
    Ok(data)
}

#[cfg(test)]
mod tests;
