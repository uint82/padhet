use std::collections::HashSet;

use super::super::index::Extent;
use super::super::metadata::{Metadata, UNKNOWN_ID};
use super::super::read_error::ReadError;
use super::super::reader::parse::{i64_at, u32_at, u64_at};
use super::super::{MAX_PATH_LEN, MAX_TLV_LEN, MAX_XATTR_COUNT};
use super::{Entry, EntryType};

pub(super) const ENTRY_RECORD_FIXED_LEN: usize = 58;
const EXTENT_LEN: usize = 12;
const TLV_HEADER_LEN: usize = 8;
const ENTRY_FLAG_SPARSE: u8 = 1 << 0;
const ENTRY_FLAG_MANIFEST_HASH: u8 = 1 << 1;
const KNOWN_ENTRY_FLAGS: u8 = ENTRY_FLAG_SPARSE | ENTRY_FLAG_MANIFEST_HASH;

pub(super) fn parse_record(
    records: &[u8],
    offset: usize,
    strings: &[u8],
) -> Result<(Entry, usize), ReadError> {
    let fixed = take(records, offset, ENTRY_RECORD_FIXED_LEN, "index record")?;
    let id = u32_at(fixed, 0);
    if id == 0 {
        return Err(ReadError::Invalid("entry id", 0));
    }
    let entry_type = EntryType::from_id(fixed[4])
        .ok_or(ReadError::Invalid("entry type", u64::from(fixed[4])))?;
    validate_entry_flags(fixed[5])?;
    let metadata = Metadata {
        mode: u32_at(fixed, 6),
        uid: optional_id(u32_at(fixed, 10)),
        gid: optional_id(u32_at(fixed, 14)),
        mtime_ms: i64_at(fixed, 18),
    };
    let size = u64_at(fixed, 26);
    if size > i64::MAX as u64 {
        return Err(ReadError::TooLarge("entry size"));
    }
    let path = read_path(strings, u32_at(fixed, 34), u32_at(fixed, 38))?;
    let link_target = read_link(entry_type, strings, u32_at(fixed, 42), u32_at(fixed, 46))?;
    let extents_start = offset + ENTRY_RECORD_FIXED_LEN;
    let (extents, extents_end) = parse_extents(records, extents_start, u32_at(fixed, 50))?;
    validate_extents(entry_type, size, &extents)?;
    let next = skip_xattrs(records, extents_end, u32_at(fixed, 54))?;
    Ok((
        Entry {
            id,
            entry_type,
            metadata,
            size,
            path,
            link_target,
            extents,
        },
        next,
    ))
}

fn take<'a>(
    bytes: &'a [u8],
    offset: usize,
    len: usize,
    field: &'static str,
) -> Result<&'a [u8], ReadError> {
    let end = offset.checked_add(len).ok_or(ReadError::TooLarge(field))?;
    bytes
        .get(offset..end)
        .ok_or(ReadError::Invalid(field, offset as u64))
}

fn validate_entry_flags(flags: u8) -> Result<(), ReadError> {
    if flags & !KNOWN_ENTRY_FLAGS != 0 {
        return Err(ReadError::Invalid("entry flags", u64::from(flags)));
    }
    if flags & ENTRY_FLAG_SPARSE != 0 {
        return Err(ReadError::Unsupported("sparse entries"));
    }
    if flags & ENTRY_FLAG_MANIFEST_HASH != 0 {
        return Err(ReadError::Unsupported("manifest hash"));
    }
    Ok(())
}

fn optional_id(id: u32) -> Option<u32> {
    (id != UNKNOWN_ID).then_some(id)
}

fn read_path(strings: &[u8], offset: u32, len: u32) -> Result<String, ReadError> {
    validate_text_len(len, "path length")?;
    let bytes = string_slice(strings, offset, len, "path range")?;
    decode_text(bytes, offset, "path encoding")
}

fn read_link(
    entry_type: EntryType,
    strings: &[u8],
    offset: u32,
    len: u32,
) -> Result<Option<String>, ReadError> {
    if !matches!(entry_type, EntryType::Symlink | EntryType::Hardlink) {
        if len != 0 {
            return Err(ReadError::Invalid("link length", u64::from(len)));
        }
        return Ok(None);
    }
    validate_text_len(len, "link target length")?;
    let bytes = string_slice(strings, offset, len, "link target range")?;
    decode_text(bytes, offset, "link target encoding").map(Some)
}

fn validate_text_len(len: u32, field: &'static str) -> Result<(), ReadError> {
    if len == 0 {
        return Err(ReadError::Invalid(field, 0));
    }
    if len as usize > MAX_PATH_LEN {
        return Err(ReadError::TooLarge(field));
    }
    Ok(())
}

fn decode_text(bytes: &[u8], offset: u32, field: &'static str) -> Result<String, ReadError> {
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(|_| ReadError::Invalid(field, u64::from(offset)))
}

fn string_slice<'a>(
    strings: &'a [u8],
    offset: u32,
    len: u32,
    field: &'static str,
) -> Result<&'a [u8], ReadError> {
    let start = offset as usize;
    let end = start
        .checked_add(len as usize)
        .ok_or(ReadError::TooLarge(field))?;
    strings
        .get(start..end)
        .ok_or(ReadError::Invalid(field, u64::from(offset)))
}

fn parse_extents(
    records: &[u8],
    offset: usize,
    count: u32,
) -> Result<(Vec<Extent>, usize), ReadError> {
    let count = count as usize;
    let len = count
        .checked_mul(EXTENT_LEN)
        .ok_or(ReadError::TooLarge("extent count"))?;
    let bytes = take(records, offset, len, "index record")?;
    let mut extents = Vec::with_capacity(count);
    for chunk in bytes.chunks_exact(EXTENT_LEN) {
        let extent = Extent {
            block_id: u32_at(chunk, 0),
            offset: u32_at(chunk, 4),
            len: u32_at(chunk, 8),
        };
        if extent.len == 0 {
            return Err(ReadError::Invalid("extent length", 0));
        }
        extents.push(extent);
    }
    Ok((extents, offset + len))
}

fn validate_extents(entry_type: EntryType, size: u64, extents: &[Extent]) -> Result<(), ReadError> {
    if entry_type != EntryType::File {
        if !extents.is_empty() {
            return Err(ReadError::Invalid("extent count", extents.len() as u64));
        }
        if matches!(entry_type, EntryType::Symlink | EntryType::Hardlink) && size != 0 {
            return Err(ReadError::Invalid("entry size", size));
        }
        return Ok(());
    }
    let total = extents
        .iter()
        .try_fold(0u64, |total, extent| {
            total.checked_add(u64::from(extent.len))
        })
        .ok_or(ReadError::TooLarge("entry size"))?;
    if total != size {
        return Err(ReadError::Invalid("entry size", size));
    }
    reject_overlaps(extents)
}

fn reject_overlaps(extents: &[Extent]) -> Result<(), ReadError> {
    let mut ranges: Vec<(u32, u32, u32)> = extents
        .iter()
        .map(|extent| (extent.block_id, extent.offset, extent.len))
        .collect();
    ranges.sort_unstable_by_key(|&(block_id, offset, _)| (block_id, offset));
    for pair in ranges.windows(2) {
        let (block_id, offset, len) = pair[0];
        let (next_block_id, next_offset, _) = pair[1];
        let end = u64::from(offset) + u64::from(len);
        if block_id == next_block_id && end > u64::from(next_offset) {
            return Err(ReadError::Invalid("overlapping extents", u64::from(offset)));
        }
    }
    Ok(())
}

fn skip_xattrs(records: &[u8], mut offset: usize, count: u32) -> Result<usize, ReadError> {
    if count > MAX_XATTR_COUNT {
        return Err(ReadError::TooLarge("xattr count"));
    }
    for _ in 0..count {
        let header = take(records, offset, TLV_HEADER_LEN, "metadata TLV")?;
        let len = u32_at(header, 4);
        if len > MAX_TLV_LEN {
            return Err(ReadError::TooLarge("metadata TLV"));
        }
        let len = len as usize;
        let end = offset
            .checked_add(TLV_HEADER_LEN)
            .and_then(|start| start.checked_add(len))
            .ok_or(ReadError::TooLarge("metadata TLV"))?;
        if end > records.len() {
            return Err(ReadError::Invalid("metadata TLV", len as u64));
        }
        offset = end;
    }
    Ok(offset)
}

pub(super) fn reject_duplicate_ids(entries: &[Entry]) -> Result<(), ReadError> {
    let mut ids = HashSet::with_capacity(entries.len());
    for entry in entries {
        if !ids.insert(entry.id) {
            return Err(ReadError::Invalid("entry id", u64::from(entry.id)));
        }
    }
    Ok(())
}
