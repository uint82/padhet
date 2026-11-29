use std::fs;
use std::mem::size_of;
use std::path::Path;

use super::*;
use crate::format::{ARCHIVE_HEADER_LEN, Metadata, PREAMBLE_LEN, Reader};

const GOLDEN_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
const BLOCK_SIZE: u32 = 1024;
const EMPTY: &[u8] = include_bytes!("../../../../tests/golden/empty.pdh");
const ONE_FILE_STORE: &[u8] = include_bytes!("../../../../tests/golden/one-file-store.pdh");
const ONE_FILE_BALANCED: &[u8] = include_bytes!("../../../../tests/golden/one-file-balanced.pdh");
const DIRECTORY_FILE_SYMLINK: &[u8] =
    include_bytes!("../../../../tests/golden/directory-file-symlink.pdh");
const UNKNOWN_TLV: &[u8] = include_bytes!("../../../../tests/golden/unknown-tlv.pdh");

const STORE_PATH: &str = "hello.txt";
const STORE_DATA: &[u8] = b"hello golden fixture\n";
const BALANCED_PATH: &str = "repeat.txt";
const BALANCED_LINE: &[u8] = b"padhet golden fixture\n";
const BALANCED_REPEATS: usize = 32;
const MIXED_DIRECTORY: &str = "docs";
const MIXED_FILE: &str = "docs/note.txt";
const MIXED_LINK: &str = "docs/link";
const MIXED_FILE_DATA: &[u8] = b"hello golden\n";
const MIXED_LINK_TARGET: &str = "note.txt";
const SYMLINK_METADATA: Metadata = Metadata {
    mode: 0o777,
    uid: None,
    gid: None,
    mtime_ms: 0,
};
const TLV_PATH: &str = "tlv.txt";
const TLV_DATA: &[u8] = b"payload";
const UNKNOWN_TLV_TAG: u16 = 0xFFFF;
const UNKNOWN_TLV_PAYLOAD: [u8; 4] = [0xDE, 0xAD, 0xBE, 0xEF];
const TLV_HEADER_LEN: usize = 8;
const TLV_FLAGS_NONE: u8 = 0;
const TLV_OS_PORTABLE: u8 = 0;
const XATTR_COUNT: u32 = 1;
const XATTR_COUNT_OFFSET: usize = 54;
const INDEX_RECORDS_LEN_OFFSET: usize = 16;
const FOOTER_INDEX_LEN_OFFSET: usize = 8;
const BLOCK_CODEC_OFFSET: usize = PREAMBLE_LEN + ARCHIVE_HEADER_LEN + 1;

fn empty_archive() -> Vec<u8> {
    Writer::new(Vec::new(), options(Codec::Store, BLOCK_SIZE))
        .expect("writer")
        .finish()
        .expect("finish")
}

fn store_archive() -> Vec<u8> {
    archive(Codec::Store, BLOCK_SIZE, |writer| {
        writer.add_file(STORE_PATH, STORE_DATA).expect("file");
    })
}

fn balanced_data() -> Vec<u8> {
    BALANCED_LINE.repeat(BALANCED_REPEATS)
}

fn balanced_archive() -> Vec<u8> {
    let data = balanced_data();
    archive(Codec::Balanced, BLOCK_SIZE, |writer| {
        writer.add_file(BALANCED_PATH, &data).expect("file");
    })
}

fn mixed_archive() -> Vec<u8> {
    archive(Codec::Store, BLOCK_SIZE, |writer| {
        writer.add_directory(MIXED_DIRECTORY).expect("directory");
        writer.add_file(MIXED_FILE, MIXED_FILE_DATA).expect("file");
        writer
            .add_symlink(MIXED_LINK, MIXED_LINK_TARGET, SYMLINK_METADATA)
            .expect("symlink");
    })
}

fn unknown_tlv_bytes() -> Vec<u8> {
    let mut tlv = Vec::with_capacity(TLV_HEADER_LEN + UNKNOWN_TLV_PAYLOAD.len());
    tlv.extend_from_slice(&UNKNOWN_TLV_TAG.to_le_bytes());
    tlv.push(TLV_FLAGS_NONE);
    tlv.push(TLV_OS_PORTABLE);
    tlv.extend_from_slice(&(UNKNOWN_TLV_PAYLOAD.len() as u32).to_le_bytes());
    tlv.extend_from_slice(&UNKNOWN_TLV_PAYLOAD);
    tlv
}

fn inject_unknown_tlv(bytes: &[u8]) -> Vec<u8> {
    let index_start = index_offset(bytes);
    let old_index_len = index_len(bytes);
    let index_end = index_start + old_index_len;
    let record = record_offset(bytes);
    let record_in_index = record - index_start;
    let tlv = unknown_tlv_bytes();
    let tlv_start = record_in_index + record_len(bytes, record);
    let mut index = bytes[index_start..index_end].to_vec();
    index.splice(tlv_start..tlv_start, tlv.iter().copied());
    let count = record_in_index + XATTR_COUNT_OFFSET;
    index[count..count + size_of::<u32>()].copy_from_slice(&XATTR_COUNT.to_le_bytes());
    let records_len = u64_at(&index, INDEX_RECORDS_LEN_OFFSET) + tlv.len() as u64;
    index[INDEX_RECORDS_LEN_OFFSET..INDEX_RECORDS_LEN_OFFSET + size_of::<u64>()]
        .copy_from_slice(&records_len.to_le_bytes());

    let mut result = bytes[..index_start].to_vec();
    result.extend_from_slice(&index);
    let mut footer = bytes[index_end..].to_vec();
    footer[FOOTER_INDEX_LEN_OFFSET..FOOTER_INDEX_LEN_OFFSET + size_of::<u64>()]
        .copy_from_slice(&(old_index_len as u64 + tlv.len() as u64).to_le_bytes());
    result.extend_from_slice(&footer);
    refresh_index_crc(&mut result);
    result
}

fn unknown_tlv_archive() -> Vec<u8> {
    let bytes = archive(Codec::Store, BLOCK_SIZE, |writer| {
        writer.add_file(TLV_PATH, TLV_DATA).expect("file");
    });
    inject_unknown_tlv(&bytes)
}

fn fixtures() -> [(&'static str, Vec<u8>); 5] {
    [
        ("empty.pdh", empty_archive()),
        ("one-file-store.pdh", store_archive()),
        ("one-file-balanced.pdh", balanced_archive()),
        ("directory-file-symlink.pdh", mixed_archive()),
        ("unknown-tlv.pdh", unknown_tlv_archive()),
    ]
}

#[test]
#[ignore = "writes golden fixtures"]
fn regenerate_golden_fixtures() {
    let directory = Path::new(GOLDEN_DIR);
    fs::create_dir_all(directory).expect("directory");
    for (name, bytes) in fixtures() {
        fs::write(directory.join(name), bytes).expect("fixture");
    }
}

#[test]
fn empty_archive_matches_the_fixture() {
    assert_eq!(empty_archive().as_slice(), EMPTY);
}

#[test]
fn store_archive_matches_the_fixture() {
    assert_eq!(store_archive().as_slice(), ONE_FILE_STORE);
}

#[test]
fn balanced_archive_matches_the_fixture() {
    assert_eq!(balanced_archive().as_slice(), ONE_FILE_BALANCED);
}

#[test]
fn directory_file_symlink_archive_matches_the_fixture() {
    assert_eq!(mixed_archive().as_slice(), DIRECTORY_FILE_SYMLINK);
}

#[test]
fn unknown_tlv_archive_matches_the_fixture() {
    assert_eq!(unknown_tlv_archive().as_slice(), UNKNOWN_TLV);
}

#[test]
fn empty_fixture_lists_no_entries() {
    assert!(open(EMPTY).entries().is_empty());
}

#[test]
fn store_fixture_reads_the_file() {
    let mut reader = open(ONE_FILE_STORE);
    assert_eq!(reader.read_entry(0).expect("data").as_slice(), STORE_DATA);
}

#[test]
fn balanced_fixture_uses_the_balanced_codec() {
    assert_eq!(ONE_FILE_BALANCED[BLOCK_CODEC_OFFSET], Codec::Balanced.id());
}

#[test]
fn balanced_fixture_reads_the_file() {
    let mut reader = open(ONE_FILE_BALANCED);
    assert_eq!(reader.read_entry(0).expect("data"), balanced_data());
}

#[test]
fn directory_file_symlink_fixture_lists_entries() {
    let reader = open(DIRECTORY_FILE_SYMLINK);
    let entries = reader.entries();

    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].path, MIXED_DIRECTORY);
    assert_eq!(entries[0].entry_type, EntryType::Directory);
    assert_eq!(entries[1].path, MIXED_FILE);
    assert_eq!(entries[2].entry_type, EntryType::Symlink);
    assert_eq!(entries[2].link_target.as_deref(), Some(MIXED_LINK_TARGET));
    assert_eq!(entries[2].metadata.mode, SYMLINK_METADATA.mode);
}

#[test]
fn directory_file_symlink_fixture_reads_the_file() {
    let mut reader = open(DIRECTORY_FILE_SYMLINK);
    let index = reader.entry_index(MIXED_FILE).expect("entry");

    assert_eq!(
        reader.read_entry(index).expect("data").as_slice(),
        MIXED_FILE_DATA
    );
}

#[test]
fn unknown_tlv_fixture_contains_the_tlv() {
    let record = record_offset(UNKNOWN_TLV);
    let tlv = record + record_len(UNKNOWN_TLV, record);
    let expected = unknown_tlv_bytes();

    assert_eq!(
        u32_at(UNKNOWN_TLV, record + XATTR_COUNT_OFFSET),
        XATTR_COUNT
    );
    assert_eq!(&UNKNOWN_TLV[tlv..tlv + expected.len()], expected.as_slice());
}

#[test]
fn unknown_tlv_fixture_reads_the_entry() {
    let mut reader = open(UNKNOWN_TLV);

    assert_eq!(reader.entries()[0].path, TLV_PATH);
    assert_eq!(reader.read_entry(0).expect("data").as_slice(), TLV_DATA);
}

#[test]
fn streaming_reader_reads_the_store_fixture() {
    let mut reader = Reader::new(ONE_FILE_STORE).expect("reader");
    let block = reader.next_block().expect("block").expect("data");

    assert_eq!(block.data.as_slice(), STORE_DATA);
}

#[test]
fn streaming_reader_stops_at_the_index_in_the_empty_fixture() {
    let mut reader = Reader::new(EMPTY).expect("reader");

    assert!(reader.next_block().expect("block").is_none());
}
