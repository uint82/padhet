use super::super::crc32c::crc32c;
use super::super::read_error::ReadError;
use super::super::reader::parse::{u16_at, u32_at, u64_at};
use super::super::{FOOTER_LEN, INDEX_HEADER_LEN, INDEX_MAGIC, MAGIC};
use super::Entry;
use super::record::{ENTRY_RECORD_FIXED_LEN, parse_record, reject_duplicate_ids};

const INDEX_VERSION: u16 = 0;
const INDEX_FLAG_MANIFEST: u16 = 1 << 0;
const KNOWN_INDEX_FLAGS: u16 = INDEX_FLAG_MANIFEST;

pub(super) struct Footer {
    pub(super) index_offset: u64,
    pub(super) index_len: u64,
    pub(super) entry_count: u64,
    pub(super) index_crc: u32,
}

pub(super) fn parse_footer(bytes: &[u8; FOOTER_LEN]) -> Result<Footer, ReadError> {
    if bytes[32..] != MAGIC {
        return Err(ReadError::Invalid("footer magic", u64_at(bytes, 32)));
    }
    let expected = u32_at(bytes, 28);
    let actual = crc32c(&bytes[..28]);
    if expected != actual {
        return Err(ReadError::CrcMismatch("footer", expected, actual));
    }
    Ok(Footer {
        index_offset: u64_at(bytes, 0),
        index_len: u64_at(bytes, 8),
        entry_count: u64_at(bytes, 16),
        index_crc: u32_at(bytes, 24),
    })
}

pub(super) fn parse_index(bytes: &[u8], footer_count: u64) -> Result<Vec<Entry>, ReadError> {
    let header = IndexHeader::parse(bytes, footer_count)?;
    let records_end = INDEX_HEADER_LEN + header.records_len;
    let records = &bytes[INDEX_HEADER_LEN..records_end];
    let strings = &bytes[records_end..];
    let mut entries = Vec::with_capacity(header.entry_count as usize);
    let mut offset = 0;
    for _ in 0..header.entry_count {
        let (entry, next) = parse_record(records, offset, strings)?;
        entries.push(entry);
        offset = next;
    }
    if offset != records.len() {
        return Err(ReadError::Invalid("index records", offset as u64));
    }
    reject_duplicate_ids(&entries)?;
    Ok(entries)
}

struct IndexHeader {
    entry_count: u32,
    records_len: usize,
}

impl IndexHeader {
    fn parse(bytes: &[u8], footer_count: u64) -> Result<Self, ReadError> {
        if bytes.len() < INDEX_HEADER_LEN {
            return Err(ReadError::Invalid("index length", bytes.len() as u64));
        }
        if bytes[..4] != INDEX_MAGIC {
            return Err(ReadError::Invalid(
                "index magic",
                u64::from(u32_at(bytes, 0)),
            ));
        }
        if u16_at(bytes, 4) != INDEX_VERSION {
            return Err(ReadError::Unsupported("index version"));
        }
        let flags = u16_at(bytes, 6);
        if flags & !KNOWN_INDEX_FLAGS != 0 {
            return Err(ReadError::Invalid("index flags", u64::from(flags)));
        }
        if flags & INDEX_FLAG_MANIFEST != 0 {
            return Err(ReadError::Unsupported("manifest"));
        }
        let entry_count = u64_at(bytes, 8);
        if entry_count > u64::from(u32::MAX) {
            return Err(ReadError::TooLarge("entry count"));
        }
        if entry_count != footer_count {
            return Err(ReadError::Invalid("entry count", entry_count));
        }
        let records_len =
            usize::try_from(u64_at(bytes, 16)).map_err(|_| ReadError::TooLarge("index records"))?;
        let strings_len =
            usize::try_from(u64_at(bytes, 24)).map_err(|_| ReadError::TooLarge("index strings"))?;
        let payload_len = bytes.len() - INDEX_HEADER_LEN;
        let lengths = records_len
            .checked_add(strings_len)
            .ok_or(ReadError::TooLarge("index length"))?;
        if lengths != payload_len {
            return Err(ReadError::Invalid("index length", payload_len as u64));
        }
        if entry_count as usize > records_len / ENTRY_RECORD_FIXED_LEN {
            return Err(ReadError::Invalid("entry count", entry_count));
        }
        Ok(Self {
            entry_count: entry_count as u32,
            records_len,
        })
    }
}
