use std::io::Read;

use super::super::crc32c::Crc32c;
use super::super::read_error::ReadError;
use super::super::{
    ARCHIVE_HEADER_LEN, BLOCK_FLAG_ENCRYPTED, BLOCK_HEADER_LEN, BLOCK_TYPE_DATA,
    BLOCK_TYPE_RECOVERY, FILTER_NONE, FLAG_HEADER_ENCRYPTED, FLAG_INDEX_ENCRYPTED, FORMAT_MAJOR,
    KNOWN_ARCHIVE_FLAGS, KNOWN_BLOCK_FLAGS, MAGIC, MAX_BLOCK_SIZE, PREAMBLE_LEN,
};
use super::{ArchiveHeader, SKIP_CHUNK};
use crate::Codec;

pub(crate) struct BlockHeader {
    pub(crate) block_type: u8,
    pub(crate) codec: Codec,
    pub(crate) flags: u8,
    pub(crate) entry_id: u32,
    pub(crate) raw_len: u32,
    pub(crate) stored_len: u32,
    pub(crate) payload_crc32c: u32,
}

impl BlockHeader {
    pub(crate) fn parse(bytes: &[u8; BLOCK_HEADER_LEN]) -> Result<Self, ReadError> {
        let block_type = parse_block_type(bytes[0])?;
        let codec = parse_codec(bytes[1])?;
        validate_filter(bytes[2])?;
        let flags = validate_block_flags(bytes[3])?;
        let entry_id = u32_at(bytes, 4);
        if block_type == BLOCK_TYPE_DATA && entry_id == 0 {
            return Err(ReadError::Invalid("data block entry id", 0));
        }
        Ok(Self {
            block_type,
            codec,
            flags,
            entry_id,
            raw_len: validate_block_len(u32_at(bytes, 8), "block raw length")?,
            stored_len: validate_block_len(u32_at(bytes, 12), "block stored length")?,
            payload_crc32c: u32_at(bytes, 16),
        })
    }
}

fn parse_block_type(kind: u8) -> Result<u8, ReadError> {
    if kind > BLOCK_TYPE_RECOVERY {
        return Err(ReadError::Invalid("block type", u64::from(kind)));
    }
    Ok(kind)
}

fn parse_codec(id: u8) -> Result<Codec, ReadError> {
    Codec::from_id(id).ok_or(ReadError::Invalid("codec id", u64::from(id)))
}

fn validate_filter(id: u8) -> Result<(), ReadError> {
    if id != FILTER_NONE {
        return Err(ReadError::Invalid("filter id", u64::from(id)));
    }
    Ok(())
}

fn validate_block_flags(flags: u8) -> Result<u8, ReadError> {
    if flags & !KNOWN_BLOCK_FLAGS != 0 {
        return Err(ReadError::Invalid("block flags", u64::from(flags)));
    }
    if flags & BLOCK_FLAG_ENCRYPTED != 0 {
        return Err(ReadError::Unsupported("encrypted blocks"));
    }
    Ok(flags)
}

fn validate_block_len(len: u32, field: &'static str) -> Result<u32, ReadError> {
    if len > MAX_BLOCK_SIZE {
        return Err(ReadError::TooLarge(field));
    }
    Ok(len)
}

struct Preamble {
    header_len: u32,
    header_crc: u32,
}

fn read_preamble<R: Read>(reader: &mut R) -> Result<Preamble, ReadError> {
    let mut bytes = [0; PREAMBLE_LEN];
    reader.read_exact(&mut bytes)?;
    if bytes[..8] != MAGIC {
        return Err(ReadError::BadMagic);
    }
    let major = u16_at(&bytes, 8);
    let minor = u16_at(&bytes, 10);
    if major != FORMAT_MAJOR {
        return Err(ReadError::UnsupportedVersion { major, minor });
    }
    let flags = u64_at(&bytes, 12);
    if flags & !KNOWN_ARCHIVE_FLAGS != 0 {
        return Err(ReadError::Invalid("archive flags", flags));
    }
    if flags & (FLAG_HEADER_ENCRYPTED | FLAG_INDEX_ENCRYPTED) != 0 {
        return Err(ReadError::Unsupported("encrypted archives"));
    }
    let header_len = u32_at(&bytes, 20);
    if header_len < ARCHIVE_HEADER_LEN as u32 {
        return Err(ReadError::Invalid("header length", u64::from(header_len)));
    }
    Ok(Preamble {
        header_len,
        header_crc: u32_at(&bytes, 24),
    })
}

pub(crate) fn read_header<R: Read>(reader: &mut R) -> Result<ArchiveHeader, ReadError> {
    let preamble = read_preamble(reader)?;
    let mut bytes = [0; ARCHIVE_HEADER_LEN];
    reader.read_exact(&mut bytes)?;
    let mut crc = Crc32c::new();
    crc.update(&bytes);
    let extra = u64::from(preamble.header_len - ARCHIVE_HEADER_LEN as u32);
    skip_with_crc(reader, extra, &mut crc)?;
    let actual = crc.finish();
    if actual != preamble.header_crc {
        return Err(ReadError::CrcMismatch(
            "header",
            preamble.header_crc,
            actual,
        ));
    }
    parse_archive_header(&bytes)
}

fn parse_archive_header(bytes: &[u8; ARCHIVE_HEADER_LEN]) -> Result<ArchiveHeader, ReadError> {
    let block_size = u32_at(bytes, 24);
    if block_size == 0 || block_size > MAX_BLOCK_SIZE {
        return Err(ReadError::Invalid("block size", u64::from(block_size)));
    }
    let default_codec = Codec::from_id(bytes[28]);
    let mut archive_id = [0; 16];
    archive_id.copy_from_slice(&bytes[..16]);
    Ok(ArchiveHeader {
        archive_id,
        created_unix_ms: i64_at(bytes, 16),
        block_size,
        default_codec,
        default_filter: bytes[29],
        default_level: bytes[30],
        metadata_version: bytes[31],
        index_codec: bytes[32],
    })
}

pub(super) fn read_prefix<R: Read>(reader: &mut R) -> Result<[u8; 4], ReadError> {
    let mut prefix = [0; 4];
    reader.read_exact(&mut prefix)?;
    Ok(prefix)
}

pub(super) fn skip_with_crc<R: Read>(
    reader: &mut R,
    mut len: u64,
    crc: &mut Crc32c,
) -> Result<(), ReadError> {
    let mut buffer = [0; SKIP_CHUNK];
    while len > 0 {
        let take = len.min(SKIP_CHUNK as u64) as usize;
        reader.read_exact(&mut buffer[..take])?;
        crc.update(&buffer[..take]);
        len -= take as u64;
    }
    Ok(())
}

pub(crate) fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

pub(crate) fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

pub(crate) fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}

pub(crate) fn i64_at(bytes: &[u8], offset: usize) -> i64 {
    u64_at(bytes, offset) as i64
}
