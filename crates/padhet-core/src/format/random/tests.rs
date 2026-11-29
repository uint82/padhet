use std::io::Cursor;

use super::*;
use crate::Codec;
use crate::format::crc32c::crc32c;
use crate::format::{FOOTER_LEN, INDEX_HEADER_LEN, MAX_PATH_LEN, WriteOptions, Writer};

const ARCHIVE_ID: [u8; 16] = [0x42; 16];

fn options(codec: Codec, block_size: u32) -> WriteOptions {
    WriteOptions {
        archive_id: ARCHIVE_ID,
        created_unix_ms: 0,
        block_size,
        codec,
    }
}

fn archive(codec: Codec, block_size: u32, build: impl FnOnce(&mut Writer<Vec<u8>>)) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new(), options(codec, block_size)).expect("writer");
    build(&mut writer);
    writer.finish().expect("finish")
}

fn sample() -> Vec<u8> {
    archive(Codec::Store, 1024, |writer| {
        writer.add_directory("docs").expect("directory");
        writer.add_file("docs/readme.txt", b"hello").expect("file");
    })
}

fn open(bytes: &[u8]) -> RandomAccessReader<Cursor<&[u8]>> {
    RandomAccessReader::new(Cursor::new(bytes)).expect("reader")
}

fn open_with_limits(bytes: &[u8], limits: ReadLimits) -> RandomAccessReader<Cursor<&[u8]>> {
    RandomAccessReader::with_limits(Cursor::new(bytes), limits).expect("reader")
}

fn open_error(bytes: &[u8]) -> ReadError {
    match RandomAccessReader::new(Cursor::new(bytes)) {
        Ok(_) => panic!("reader opened"),
        Err(error) => error,
    }
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("four bytes"))
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().expect("eight bytes"))
}

fn index_offset(bytes: &[u8]) -> usize {
    u64_at(bytes, bytes.len() - FOOTER_LEN) as usize
}

fn index_len(bytes: &[u8]) -> usize {
    u64_at(bytes, bytes.len() - FOOTER_LEN + 8) as usize
}

fn record_offset(bytes: &[u8]) -> usize {
    index_offset(bytes) + INDEX_HEADER_LEN
}

fn record_len(bytes: &[u8], offset: usize) -> usize {
    let extents = u32_at(bytes, offset + 50) as usize;
    58 + extents * 12
}

fn second_record_offset(bytes: &[u8]) -> usize {
    let first = record_offset(bytes);
    first + record_len(bytes, first)
}

fn strings_offset(bytes: &[u8]) -> usize {
    index_offset(bytes) + INDEX_HEADER_LEN + u64_at(bytes, index_offset(bytes) + 16) as usize
}

fn refresh_header_crc(bytes: &mut [u8]) {
    let crc = crc32c(&bytes[32..68]);
    bytes[24..28].copy_from_slice(&crc.to_le_bytes());
}

fn refresh_footer_crc(bytes: &mut [u8]) {
    let footer = bytes.len() - FOOTER_LEN;
    let crc = crc32c(&bytes[footer..footer + 28]);
    bytes[footer + 28..footer + 32].copy_from_slice(&crc.to_le_bytes());
}

fn refresh_index_crc(bytes: &mut [u8]) {
    let offset = index_offset(bytes);
    let len = index_len(bytes);
    let crc = crc32c(&bytes[offset..offset + len]);
    let footer = bytes.len() - FOOTER_LEN;
    bytes[footer + 24..footer + 28].copy_from_slice(&crc.to_le_bytes());
    refresh_footer_crc(bytes);
}

mod golden;
mod index;
mod limits;
mod links;
mod read;
mod records;

#[test]
fn lists_entries_in_index_order() {
    let bytes = sample();
    let reader = open(&bytes);
    let entries = reader.entries();

    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].id, 1);
    assert_eq!(entries[0].path, "docs");
    assert_eq!(entries[0].entry_type, EntryType::Directory);
    assert_eq!(entries[0].size, 0);
    assert_eq!(entries[1].id, 2);
    assert_eq!(entries[1].path, "docs/readme.txt");
    assert_eq!(entries[1].entry_type, EntryType::File);
    assert_eq!(entries[1].size, 5);
}

#[test]
fn finds_an_entry_by_path() {
    let bytes = sample();
    let reader = open(&bytes);

    assert_eq!(reader.entry_index("docs/readme.txt"), Some(1));
    assert_eq!(reader.entry_index("missing"), None);
}

#[test]
fn opens_an_empty_archive() {
    let bytes = archive(Codec::Store, 1024, |_| {});
    let reader = open(&bytes);

    assert!(reader.entries().is_empty());
}
