use super::*;
use crate::format::Metadata;
use crate::format::index::ENTRY_TYPE_SYMLINK;

#[test]
fn reads_a_symlink_target() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_symlink("link", "target", Metadata::default())
            .expect("symlink");
    });
    let reader = open(&bytes);
    let entry = &reader.entries()[0];

    assert_eq!(entry.entry_type, EntryType::Symlink);
    assert_eq!(entry.link_target.as_deref(), Some("target"));
}

#[test]
fn reads_a_hardlink_target() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_hardlink("link", "target", Metadata::default())
            .expect("hardlink");
    });
    let reader = open(&bytes);
    let entry = &reader.entries()[0];

    assert_eq!(entry.entry_type, EntryType::Hardlink);
    assert_eq!(entry.link_target.as_deref(), Some("target"));
}

#[test]
fn reads_no_link_target_for_a_file() {
    let bytes = sample();
    let reader = open(&bytes);

    assert_eq!(reader.entries()[1].link_target, None);
}

#[test]
fn reads_a_multibyte_link_target() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_symlink("link", "é", Metadata::default())
            .expect("symlink");
    });
    let reader = open(&bytes);

    assert_eq!(reader.entries()[0].link_target.as_deref(), Some("é"));
}

#[test]
fn reads_a_link_target_at_the_limit() {
    let target = "a".repeat(MAX_PATH_LEN);
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_symlink("link", &target, Metadata::default())
            .expect("symlink");
    });
    let reader = open(&bytes);

    assert_eq!(reader.entries()[0].link_target.as_deref(), Some(&*target));
}

#[test]
fn rejects_a_link_without_a_target() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record + 4] = ENTRY_TYPE_SYMLINK;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("link target length", 0)));
}

#[test]
fn rejects_a_link_target_outside_the_string_table() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record + 4] = ENTRY_TYPE_SYMLINK;
    let strings_len = u64_at(&bytes, index_offset(&bytes) + 24) as u32;
    bytes[record + 42..record + 46].copy_from_slice(&strings_len.to_le_bytes());
    bytes[record + 46..record + 50].copy_from_slice(&4u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("link target range", _)));
}

#[test]
fn rejects_a_non_utf8_link_target() {
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_symlink("link", "target", Metadata::default())
            .expect("symlink");
    });
    let strings = strings_offset(&bytes);
    bytes[strings + 4] = 0xff;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(
        error,
        ReadError::Invalid("link target encoding", 4)
    ));
}

#[test]
fn rejects_a_link_target_over_the_limit() {
    let target = "a".repeat(MAX_PATH_LEN);
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_symlink("link", &target, Metadata::default())
            .expect("symlink");
    });
    let record = record_offset(&bytes);
    let len = (MAX_PATH_LEN + 1) as u32;
    bytes[record + 46..record + 50].copy_from_slice(&len.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::TooLarge("link target length")));
}

#[test]
fn rejects_a_link_with_a_size() {
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_symlink("link", "target", Metadata::default())
            .expect("symlink");
    });
    let record = record_offset(&bytes);
    bytes[record + 26..record + 34].copy_from_slice(&1u64.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("entry size", 1)));
}

#[test]
fn rejects_a_link_field_on_a_file() {
    let mut bytes = sample();
    let record = second_record_offset(&bytes);
    bytes[record + 46..record + 50].copy_from_slice(&1u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("link length", 1)));
}
