use std::io::{self, Write};

use super::*;
use crate::Codec;
use crate::format::{DEFAULT_BLOCK_SIZE, FOOTER_LEN, INDEX_HEADER_LEN};

mod links;
mod metadata;
mod streaming;

const ARCHIVE_ID: [u8; 16] = [0x42; 16];

fn options(codec: Codec) -> WriteOptions {
    WriteOptions {
        archive_id: ARCHIVE_ID,
        created_unix_ms: 0,
        block_size: DEFAULT_BLOCK_SIZE,
        codec,
    }
}

fn archive_with(options: WriteOptions, build: impl FnOnce(&mut Writer<Vec<u8>>)) -> Vec<u8> {
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    build(&mut writer);
    writer.finish().expect("finish")
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().expect("two bytes"))
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("four bytes"))
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().expect("eight bytes"))
}

fn i64_at(bytes: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(bytes[offset..offset + 8].try_into().expect("eight bytes"))
}

fn index_offset(bytes: &[u8]) -> usize {
    u64_at(bytes, bytes.len() - FOOTER_LEN) as usize
}

fn index(bytes: &[u8]) -> &[u8] {
    let offset = index_offset(bytes);
    let len = u64_at(bytes, bytes.len() - FOOTER_LEN + 8) as usize;
    &bytes[offset..offset + len]
}

fn records(bytes: &[u8]) -> &[u8] {
    let index = index(bytes);
    let len = u64_at(index, 16) as usize;
    &index[INDEX_HEADER_LEN..INDEX_HEADER_LEN + len]
}

fn strings(bytes: &[u8]) -> &[u8] {
    let index = index(bytes);
    let records_len = u64_at(index, 16) as usize;
    let strings_len = u64_at(index, 24) as usize;
    let start = INDEX_HEADER_LEN + records_len;
    &index[start..start + strings_len]
}

fn record_at(records: &[u8], offset: usize) -> &[u8] {
    let extents = u32_at(records, offset + 50) as usize;
    &records[offset..offset + 58 + extents * 12]
}

#[test]
fn empty_archive_has_a_preamble_header_index_and_footer() {
    let bytes = archive_with(options(Codec::Store), |_| {});

    assert_eq!(&bytes[..8], &MAGIC);
    assert_eq!(u16_at(&bytes, 8), FORMAT_MAJOR);
    assert_eq!(u16_at(&bytes, 10), FORMAT_MINOR);
    assert_eq!(u64_at(&bytes, 12), 0);
    assert_eq!(u32_at(&bytes, 20), ARCHIVE_HEADER_LEN as u32);
    assert_eq!(u32_at(&bytes, 24), crc32c(&bytes[32..68]));
    assert_eq!(
        bytes.len(),
        32 + ARCHIVE_HEADER_LEN + INDEX_HEADER_LEN + FOOTER_LEN
    );
    assert_eq!(index_offset(&bytes), 68);
    assert_eq!(
        u64_at(&bytes, bytes.len() - FOOTER_LEN + 8),
        INDEX_HEADER_LEN as u64
    );
    assert_eq!(u64_at(&bytes, bytes.len() - FOOTER_LEN + 16), 0);
    assert_eq!(
        u32_at(&bytes, bytes.len() - FOOTER_LEN + 24),
        crc32c(index(&bytes))
    );
    assert_eq!(
        u32_at(&bytes, bytes.len() - FOOTER_LEN + 28),
        crc32c(&bytes[bytes.len() - FOOTER_LEN..bytes.len() - 12])
    );
    assert_eq!(&bytes[bytes.len() - 8..], &MAGIC);
}

#[test]
fn writes_the_archive_id_and_creation_time() {
    let options = WriteOptions {
        archive_id: [0xab; 16],
        created_unix_ms: 1234,
        block_size: DEFAULT_BLOCK_SIZE,
        codec: Codec::Balanced,
    };
    let bytes = archive_with(options, |_| {});

    assert_eq!(&bytes[32..48], &[0xab; 16]);
    assert_eq!(i64_at(&bytes, 48), 1234);
    assert_eq!(u32_at(&bytes, 56), DEFAULT_BLOCK_SIZE);
    assert_eq!(bytes[60], Codec::Balanced.id());
    assert_eq!(bytes[61], FILTER_NONE);
    assert_eq!(bytes[62], 0);
    assert_eq!(bytes[63], METADATA_VERSION);
    assert_eq!(bytes[64], INDEX_CODEC);
}

#[test]
fn stores_file_data_in_a_block() {
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer.add_file("a.txt", b"hello").expect("file");
    });

    let block = &bytes[68..];
    assert_eq!(block[0], BLOCK_TYPE_DATA);
    assert_eq!(block[1], STORE_CODEC);
    assert_eq!(block[3], BLOCK_FLAG_LAST);
    assert_eq!(u32_at(block, 4), 1);
    assert_eq!(u32_at(block, 8), 5);
    assert_eq!(u32_at(block, 12), 5);
    assert_eq!(u32_at(block, 16), crc32c(b"hello"));
    assert_eq!(&block[24..29], b"hello");

    let index = index(&bytes);
    assert_eq!(&index[..4], b"PDHI");
    assert_eq!(u64_at(index, 8), 1);
    assert_eq!(u64_at(index, 16), 58 + 12);
    assert_eq!(u64_at(index, 24), 5);

    let record = records(&bytes);
    assert_eq!(u32_at(record, 0), 1);
    assert_eq!(record[4], ENTRY_TYPE_FILE);
    assert_eq!(u32_at(record, 6), FILE_MODE);
    assert_eq!(u32_at(record, 10), u32::MAX);
    assert_eq!(u32_at(record, 14), u32::MAX);
    assert_eq!(i64_at(record, 18), 0);
    assert_eq!(u64_at(record, 26), 5);
    assert_eq!(u32_at(record, 34), 0);
    assert_eq!(u32_at(record, 38), 5);
    assert_eq!(u32_at(record, 50), 1);
    assert_eq!(u32_at(record, 54), 0);
    assert_eq!(u32_at(record, 58), 0);
    assert_eq!(u32_at(record, 62), 0);
    assert_eq!(u32_at(record, 66), 5);
    assert_eq!(strings(&bytes), b"a.txt");
}

#[test]
fn empty_files_have_no_blocks() {
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer.add_file("empty", &[]).expect("file");
    });
    let record = records(&bytes);

    assert_eq!(index_offset(&bytes), 68);
    assert_eq!(u32_at(record, 50), 0);
    assert_eq!(u64_at(record, 26), 0);
}

#[test]
fn directories_have_no_blocks() {
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer.add_directory("dir").expect("directory");
    });
    let record = records(&bytes);

    assert_eq!(index_offset(&bytes), 68);
    assert_eq!(record[4], ENTRY_TYPE_DIRECTORY);
    assert_eq!(u32_at(record, 6), DIRECTORY_MODE);
    assert_eq!(u32_at(record, 50), 0);
}

#[test]
fn files_split_at_block_boundaries() {
    for (len, expected) in [(3usize, 1usize), (4, 1), (5, 2)] {
        let mut options = options(Codec::Store);
        options.block_size = 4;
        let data = vec![7; len];
        let bytes = archive_with(options, |writer| {
            writer.add_file("f", &data).expect("file");
        });
        let record = records(&bytes);

        assert_eq!(u32_at(record, 50), expected as u32);
        assert_eq!(index_offset(&bytes), 68 + expected * BLOCK_HEADER_LEN + len);
        assert_eq!(u32_at(record, 58), 0);
        if expected == 2 {
            assert_eq!(bytes[68 + 3], 0);
            assert_eq!(bytes[68 + BLOCK_HEADER_LEN + 4 + 3], BLOCK_FLAG_LAST);
            assert_eq!(u32_at(record, 66), 4);
            assert_eq!(u32_at(record, 70), 1);
            assert_eq!(u32_at(record, 78), 1);
        }
    }
}

#[test]
fn compressible_data_uses_the_selected_codec() {
    let mut options = options(Codec::Balanced);
    options.block_size = 1024;
    let bytes = archive_with(options, |writer| {
        writer.add_file("f", &[b'a'; 4096]).expect("file");
    });
    let block = &bytes[68..];

    assert_eq!(block[1], Codec::Balanced.id());
    assert_eq!(u32_at(block, 8), 1024);
    assert!(u32_at(block, 12) < 1024);
}

#[test]
fn incompressible_data_falls_back_to_store() {
    let bytes = archive_with(options(Codec::Balanced), |writer| {
        writer.add_file("f", &[0, 1, 2, 3]).expect("file");
    });
    let block = &bytes[68..];

    assert_eq!(block[1], STORE_CODEC);
    assert_eq!(u32_at(block, 12), 4);
    assert_eq!(&block[24..28], &[0, 1, 2, 3]);
}

#[test]
fn entry_ids_start_at_one() {
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer.add_file("a", b"a").expect("first");
        writer.add_file("b", b"b").expect("second");
    });
    let records = records(&bytes);
    let first = record_at(records, 0);
    let second = record_at(records, first.len());

    assert_eq!(u32_at(first, 0), 1);
    assert_eq!(u32_at(second, 0), 2);
}

#[test]
fn multibyte_paths_use_byte_lengths() {
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer.add_directory("é").expect("directory");
    });
    let record = records(&bytes);

    assert_eq!(u32_at(record, 38), 2);
    assert_eq!(strings(&bytes), "é".as_bytes());
}

#[test]
fn rejects_block_size_zero() {
    let mut options = options(Codec::Store);
    options.block_size = 0;
    let error = Writer::new(Vec::new(), options).err().expect("error");

    assert!(matches!(error, WriteError::InvalidBlockSize(0)));
}

#[test]
fn rejects_block_size_above_the_limit() {
    let mut options = options(Codec::Store);
    options.block_size = MAX_BLOCK_SIZE + 1;
    let error = Writer::new(Vec::new(), options).err().expect("error");

    assert!(matches!(error, WriteError::InvalidBlockSize(_)));
}

#[test]
fn rejects_empty_paths() {
    let mut writer = Writer::new(Vec::new(), options(Codec::Store)).expect("writer");
    let error = writer.add_file("", b"x").expect_err("error");

    assert!(matches!(error, WriteError::EmptyPath));
}

#[test]
fn rejects_paths_over_the_limit() {
    let mut writer = Writer::new(Vec::new(), options(Codec::Store)).expect("writer");
    let path = "a".repeat(MAX_PATH_LEN + 1);
    let error = writer.add_directory(&path).expect_err("error");

    assert!(matches!(error, WriteError::PathTooLong(_)));
}

#[test]
fn returns_the_writer_after_finish() {
    let writer = Writer::new(Vec::new(), options(Codec::Store)).expect("writer");
    let bytes = writer.finish().expect("finish");

    assert!(!bytes.is_empty());
}

#[test]
fn io_errors_are_returned() {
    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("boom"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let error = Writer::new(FailingWriter, options(Codec::Store))
        .err()
        .expect("error");

    assert!(matches!(error, WriteError::Io(_)));
}
