use super::*;

#[test]
fn writes_file_metadata() {
    let metadata = Metadata {
        mode: 0o4755,
        uid: Some(1000),
        gid: Some(100),
        mtime_ms: -1234,
    };
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer
            .add_file_with_metadata("a", b"x", metadata)
            .expect("file");
    });
    let record = records(&bytes);

    assert_eq!(u32_at(record, 6), metadata.mode);
    assert_eq!(u32_at(record, 10), 1000);
    assert_eq!(u32_at(record, 14), 100);
    assert_eq!(i64_at(record, 18), -1234);
}

#[test]
fn writes_directory_metadata() {
    let metadata = Metadata {
        mode: 0o700,
        uid: Some(1),
        gid: Some(2),
        mtime_ms: 42,
    };
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer
            .add_directory_with_metadata("dir", metadata)
            .expect("directory");
    });
    let record = records(&bytes);

    assert_eq!(u32_at(record, 6), metadata.mode);
    assert_eq!(u32_at(record, 10), 1);
    assert_eq!(u32_at(record, 14), 2);
    assert_eq!(i64_at(record, 18), 42);
}

#[test]
fn rejects_reserved_owner_ids() {
    let cases = [
        (
            Metadata {
                uid: Some(u32::MAX),
                ..Metadata::default()
            },
            "uid",
        ),
        (
            Metadata {
                gid: Some(u32::MAX),
                ..Metadata::default()
            },
            "gid",
        ),
    ];
    for (metadata, field) in cases {
        let mut writer = Writer::new(Vec::new(), options(Codec::Store)).expect("writer");
        let error = writer
            .add_file_with_metadata("a", b"", metadata)
            .expect_err("error");

        assert!(matches!(error, WriteError::InvalidMetadata(name) if name == field));
    }
}
