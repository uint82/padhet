use super::*;
use crate::Codec;

#[test]
fn default_ratio_is_1000() {
    assert_eq!(ReadLimits::default().max_ratio, Some(1000));
}

#[test]
fn default_has_no_entry_size_limit() {
    assert_eq!(ReadLimits::default().max_entry_size, None);
}

#[test]
fn reads_an_entry_at_the_size_limit() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_file("f", b"hello").expect("file");
    });
    let limits = ReadLimits {
        max_entry_size: Some(5),
        max_ratio: None,
    };
    let mut reader = open_with_limits(&bytes, limits);

    assert_eq!(reader.read_entry(0).expect("data"), b"hello");
}

#[test]
fn rejects_an_entry_over_the_size_limit() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_file("f", b"hello").expect("file");
    });
    let limits = ReadLimits {
        max_entry_size: Some(4),
        max_ratio: None,
    };
    let mut reader = open_with_limits(&bytes, limits);
    let error = reader.read_entry(0).expect_err("error");

    assert!(matches!(error, ReadError::LimitExceeded("entry size")));
}

#[test]
fn reads_an_entry_at_the_ratio_limit() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_file("f", b"hello").expect("file");
    });
    let limits = ReadLimits {
        max_entry_size: None,
        max_ratio: Some(1),
    };
    let mut reader = open_with_limits(&bytes, limits);

    assert_eq!(reader.read_entry(0).expect("data"), b"hello");
}

#[test]
fn rejects_an_entry_over_the_ratio_limit() {
    let data = vec![0; 4096];
    let bytes = archive(Codec::Balanced, 1024, |writer| {
        writer.add_file("f", &data).expect("file");
    });
    let limits = ReadLimits {
        max_entry_size: None,
        max_ratio: Some(1),
    };
    let mut reader = open_with_limits(&bytes, limits);
    let error = reader.read_entry(0).expect_err("error");

    assert!(matches!(error, ReadError::LimitExceeded("expansion ratio")));
}

#[test]
fn reads_without_a_ratio_limit() {
    let data = vec![0; 4096];
    let bytes = archive(Codec::Balanced, 1024, |writer| {
        writer.add_file("f", &data).expect("file");
    });
    let limits = ReadLimits {
        max_entry_size: None,
        max_ratio: None,
    };
    let mut reader = open_with_limits(&bytes, limits);

    assert_eq!(reader.read_entry(0).expect("data").len(), data.len());
}
