use super::*;
use crate::format::index::{ENTRY_TYPE_HARDLINK, ENTRY_TYPE_SYMLINK};

fn link_metadata() -> Metadata {
    Metadata {
        mode: 0o777,
        uid: Some(1),
        gid: Some(2),
        mtime_ms: 3,
    }
}

#[test]
fn writes_a_symlink_record() {
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer
            .add_symlink("link", "target", link_metadata())
            .expect("symlink");
    });
    let record = records(&bytes);

    assert_eq!(record[4], ENTRY_TYPE_SYMLINK);
    assert_eq!(u32_at(record, 6), 0o777);
    assert_eq!(u32_at(record, 10), 1);
    assert_eq!(u32_at(record, 14), 2);
    assert_eq!(i64_at(record, 18), 3);
    assert_eq!(u64_at(record, 26), 0);
    assert_eq!(u32_at(record, 42), 4);
    assert_eq!(u32_at(record, 46), 6);
    assert_eq!(u32_at(record, 50), 0);
    assert_eq!(strings(&bytes), b"linktarget");
}

#[test]
fn writes_a_hardlink_record() {
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer
            .add_hardlink("link", "target", link_metadata())
            .expect("hardlink");
    });
    let record = records(&bytes);

    assert_eq!(record[4], ENTRY_TYPE_HARDLINK);
    assert_eq!(u32_at(record, 42), 4);
    assert_eq!(u32_at(record, 46), 6);
    assert_eq!(strings(&bytes), b"linktarget");
}

#[test]
fn rejects_an_empty_link_target() {
    let mut writer = Writer::new(Vec::new(), options(Codec::Store)).expect("writer");
    let error = writer
        .add_symlink("link", "", Metadata::default())
        .expect_err("error");

    assert!(matches!(error, WriteError::EmptyLink));
}

#[test]
fn rejects_a_link_target_over_the_limit() {
    let mut writer = Writer::new(Vec::new(), options(Codec::Store)).expect("writer");
    let target = "a".repeat(MAX_PATH_LEN + 1);
    let error = writer
        .add_hardlink("link", &target, Metadata::default())
        .expect_err("error");

    assert!(matches!(error, WriteError::LinkTooLong(len) if len == MAX_PATH_LEN + 1));
}
