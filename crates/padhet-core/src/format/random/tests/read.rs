use super::*;
use crate::format::Metadata;

#[test]
fn reads_a_stored_file() {
    let bytes = sample();
    let mut reader = open(&bytes);

    assert_eq!(reader.read_entry(1).expect("data"), b"hello");
}

#[test]
fn reads_an_empty_file() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_file("empty", &[]).expect("file");
    });
    let mut reader = open(&bytes);

    assert_eq!(reader.read_entry(0).expect("data"), b"");
}

#[test]
fn reads_a_file_split_across_blocks() {
    let bytes = archive(Codec::Store, 4, |writer| {
        writer.add_file("f", b"hello").expect("file");
    });
    let mut reader = open(&bytes);

    assert_eq!(reader.read_entry(0).expect("data"), b"hello");
}

#[test]
fn reads_a_compressed_file() {
    let data = vec![b'a'; 4096];
    let bytes = archive(Codec::Balanced, 1024, |writer| {
        writer.add_file("f", &data).expect("file");
    });
    let mut reader = open(&bytes);

    assert_eq!(reader.read_entry(0).expect("data"), data);
}

#[test]
fn reading_a_directory_returns_no_data() {
    let bytes = sample();
    let mut reader = open(&bytes);

    assert!(reader.read_entry(0).expect("data").is_empty());
}

#[test]
fn entry_stats_reports_payload_bytes_and_blocks() {
    let bytes = archive(Codec::Store, 4, |writer| {
        writer.add_file("f", b"hello").expect("file");
    });
    let mut reader = open(&bytes);

    assert_eq!(
        reader.entry_stats(0).expect("stats"),
        crate::format::EntryStats {
            stored_bytes: 5,
            blocks: 2,
        }
    );
}

#[test]
fn entry_stats_of_an_empty_file_are_zero() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_file("empty", &[]).expect("file");
    });
    let mut reader = open(&bytes);

    assert_eq!(
        reader.entry_stats(0).expect("stats"),
        crate::format::EntryStats::default()
    );
}

#[test]
fn entry_stats_of_a_directory_are_zero() {
    let bytes = sample();
    let mut reader = open(&bytes);

    assert_eq!(
        reader.entry_stats(0).expect("stats"),
        crate::format::EntryStats::default()
    );
}

#[test]
fn entry_stats_reject_an_unknown_entry_index() {
    let bytes = sample();
    let mut reader = open(&bytes);
    let error = reader.entry_stats(99).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("entry index", 99)));
}

#[test]
fn reading_an_unknown_entry_index_fails() {
    let bytes = sample();
    let mut reader = open(&bytes);
    let error = reader.read_entry(99).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("entry index", 99)));
}

#[test]
fn reading_a_symlink_is_unsupported() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_symlink("link", "target", Metadata::default())
            .expect("symlink");
    });
    let mut reader = open(&bytes);
    let error = reader.read_entry(0).expect_err("error");

    assert!(matches!(error, ReadError::Unsupported("entry data")));
}

#[test]
fn rejects_an_extent_block_outside_the_archive() {
    let mut bytes = sample();
    let record = second_record_offset(&bytes);
    bytes[record + 58..record + 62].copy_from_slice(&99u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let mut reader = open(&bytes);
    let error = reader.read_entry(1).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("extent block", 99)));
}

#[test]
fn rejects_an_extent_outside_its_block() {
    let mut bytes = sample();
    let record = second_record_offset(&bytes);
    bytes[record + 58 + 4..record + 58 + 8].copy_from_slice(&5u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let mut reader = open(&bytes);
    let error = reader.read_entry(1).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("extent length", 5)));
}

#[test]
fn rejects_a_corrupt_block_payload() {
    let mut bytes = sample();
    bytes[68 + BLOCK_HEADER_LEN] ^= 1;
    let mut reader = open(&bytes);
    let error = reader.read_entry(1).expect_err("error");

    assert!(matches!(error, ReadError::CrcMismatch("block", ..)));
}

#[test]
fn rejects_a_block_that_overlaps_the_index() {
    let mut bytes = sample();
    bytes[80..84].copy_from_slice(&1024u32.to_le_bytes());
    let mut reader = open(&bytes);
    let error = reader.read_entry(1).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("block length", 1024)));
}

#[test]
fn rejects_a_block_with_an_unknown_codec() {
    let mut bytes = sample();
    bytes[69] = 9;
    let mut reader = open(&bytes);
    let error = reader.read_entry(1).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("codec id", 9)));
}

#[test]
fn rejects_a_recovery_block() {
    let mut bytes = sample();
    bytes[68] = 2;
    let mut reader = open(&bytes);
    let error = reader.read_entry(1).expect_err("error");

    assert!(matches!(error, ReadError::Unsupported("recovery blocks")));
}
