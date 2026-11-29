use super::*;
use crate::format::crc32c::crc32c;
use crate::format::{
    BLOCK_TYPE_RECOVERY, DEFAULT_BLOCK_SIZE, FILTER_NONE, MAX_BLOCK_SIZE, METADATA_VERSION,
    STORE_CODEC, WriteOptions, Writer,
};

mod header;

const ARCHIVE_ID: [u8; 16] = [0x42; 16];

fn options(codec: Codec, block_size: u32) -> WriteOptions {
    WriteOptions {
        archive_id: ARCHIVE_ID,
        created_unix_ms: 1234,
        block_size,
        codec,
    }
}

fn archive(options: WriteOptions, build: impl FnOnce(&mut Writer<Vec<u8>>)) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    build(&mut writer);
    writer.finish().expect("finish")
}

fn sample() -> Vec<u8> {
    archive(options(Codec::Store, DEFAULT_BLOCK_SIZE), |writer| {
        writer.add_file("a.txt", b"hello").expect("file");
    })
}

fn index_only() -> Vec<u8> {
    archive(options(Codec::Store, DEFAULT_BLOCK_SIZE), |writer| {
        writer.add_file("empty", &[]).expect("file");
    })
}

fn open(bytes: &[u8]) -> Reader<&[u8]> {
    Reader::new(bytes).expect("reader")
}

fn index_offset(bytes: &[u8]) -> usize {
    bytes
        .windows(INDEX_MAGIC.len())
        .position(|window| window == INDEX_MAGIC)
        .expect("index")
}

fn fix_header_crc(bytes: &mut [u8]) {
    let crc = crc32c(&bytes[32..68]);
    bytes[24..28].copy_from_slice(&crc.to_le_bytes());
}

#[test]
fn parses_the_archive_header() {
    let bytes = sample();
    let reader = open(&bytes);
    let header = reader.header();

    assert_eq!(header.archive_id, ARCHIVE_ID);
    assert_eq!(header.created_unix_ms, 1234);
    assert_eq!(header.block_size, DEFAULT_BLOCK_SIZE);
    assert_eq!(header.default_codec, Some(Codec::Store));
    assert_eq!(header.default_filter, FILTER_NONE);
    assert_eq!(header.metadata_version, METADATA_VERSION);
    assert_eq!(header.index_codec, STORE_CODEC);
}

#[test]
fn empty_archive_has_no_blocks() {
    let bytes = archive(options(Codec::Store, DEFAULT_BLOCK_SIZE), |_| {});
    let mut reader = open(&bytes);

    assert!(reader.next_block().expect("block").is_none());
}

#[test]
fn reads_a_stored_block() {
    let bytes = sample();
    let mut reader = open(&bytes);
    let block = reader.next_block().expect("block").expect("data");

    assert_eq!(block.entry_id, 1);
    assert!(block.is_last);
    assert_eq!(block.data, b"hello");
    assert!(reader.next_block().expect("index").is_none());
}

#[test]
fn reads_multiple_blocks() {
    let bytes = archive(options(Codec::Store, 4), |writer| {
        writer.add_file("f", b"hello").expect("file");
    });
    let mut reader = open(&bytes);
    let first = reader.next_block().expect("block").expect("first");
    let second = reader.next_block().expect("block").expect("second");

    assert_eq!(first.data, b"hell");
    assert!(!first.is_last);
    assert_eq!(second.data, b"o");
    assert!(second.is_last);
}

#[test]
fn reads_a_compressed_block() {
    let data = vec![b'a'; 4096];
    let bytes = archive(options(Codec::Balanced, DEFAULT_BLOCK_SIZE), |writer| {
        writer.add_file("f", &data).expect("file");
    });
    let mut reader = open(&bytes);
    let block = reader.next_block().expect("block").expect("data");

    assert_eq!(block.data, data);
}

#[test]
fn reads_directories_without_blocks() {
    let bytes = archive(options(Codec::Store, DEFAULT_BLOCK_SIZE), |writer| {
        writer.add_directory("dir").expect("directory");
        writer.add_file("empty", &[]).expect("file");
    });
    let mut reader = open(&bytes);

    assert!(reader.next_block().expect("block").is_none());
}

#[test]
fn skips_padding_blocks() {
    let mut bytes = archive(options(Codec::Store, DEFAULT_BLOCK_SIZE), |_| {});
    let index_offset = index_offset(&bytes);
    let mut padding = [0; 27];
    padding[0] = BLOCK_TYPE_PADDING;
    padding[12..16].copy_from_slice(&3u32.to_le_bytes());
    bytes.splice(index_offset..index_offset, padding);

    let mut reader = open(&bytes);
    assert!(reader.next_block().expect("block").is_none());
}

#[test]
fn returns_none_after_the_index() {
    let bytes = sample();
    let mut reader = open(&bytes);
    assert!(reader.next_block().expect("block").is_some());
    assert!(reader.next_block().expect("index").is_none());
    assert!(reader.next_block().expect("done").is_none());
}

#[test]
fn skips_unknown_header_bytes() {
    let mut bytes = archive(options(Codec::Store, DEFAULT_BLOCK_SIZE), |_| {});
    bytes.splice(68..68, [0; 4]);
    bytes[20..24].copy_from_slice(&40u32.to_le_bytes());
    let crc = crc32c(&bytes[32..72]);
    bytes[24..28].copy_from_slice(&crc.to_le_bytes());

    let mut reader = open(&bytes);
    assert!(reader.next_block().expect("block").is_none());
}

#[test]
fn rejects_an_oversized_block_length() {
    let mut bytes = sample();
    bytes[80..84].copy_from_slice(&(MAX_BLOCK_SIZE + 1).to_le_bytes());
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::TooLarge("block stored length")));
}

#[test]
fn rejects_a_truncated_block() {
    let bytes = sample();
    let mut reader = open(&bytes[..68 + BLOCK_HEADER_LEN + 4]);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::Io(_)));
}

#[test]
fn rejects_a_payload_crc_mismatch() {
    let mut bytes = sample();
    bytes[68 + BLOCK_HEADER_LEN] ^= 1;
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::CrcMismatch("block", ..)));
}

#[test]
fn rejects_an_unknown_block_codec() {
    let mut bytes = sample();
    bytes[69] = 9;
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::Invalid("codec id", 9)));
}

#[test]
fn rejects_an_unsupported_filter() {
    let mut bytes = sample();
    bytes[70] = 1;
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::Invalid("filter id", 1)));
}

#[test]
fn rejects_encrypted_blocks() {
    let mut bytes = sample();
    bytes[71] |= 1;
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::Unsupported(_)));
}

#[test]
fn rejects_unknown_block_flags() {
    let mut bytes = sample();
    bytes[71] |= 0x80;
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::Invalid("block flags", _)));
}

#[test]
fn rejects_a_recovery_block() {
    let mut bytes = sample();
    bytes[68] = BLOCK_TYPE_RECOVERY;
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::Unsupported(_)));
}

#[test]
fn rejects_a_zero_entry_id() {
    let mut bytes = sample();
    bytes[72..76].fill(0);
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(
        error,
        ReadError::Invalid("data block entry id", 0)
    ));
}

#[test]
fn rejects_a_corrupt_index_prefix() {
    let mut bytes = index_only();
    let offset = index_offset(&bytes);
    bytes[offset + 1] = b'X';
    let mut reader = open(&bytes);
    let error = reader.next_block().expect_err("error");

    assert!(matches!(error, ReadError::Invalid("block type", _)));
}
