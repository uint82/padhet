use super::*;

#[test]
fn rejects_bad_magic() {
    let mut bytes = sample();
    bytes[0] = 0;
    let error = Reader::new(&bytes[..]).expect_err("error");

    assert!(matches!(error, ReadError::BadMagic));
}

#[test]
fn rejects_a_different_major_version() {
    let mut bytes = sample();
    bytes[8..10].copy_from_slice(&1u16.to_le_bytes());
    let error = Reader::new(&bytes[..]).expect_err("error");

    assert!(matches!(
        error,
        ReadError::UnsupportedVersion { major: 1, .. }
    ));
}

#[test]
fn rejects_unknown_archive_flags() {
    let mut bytes = sample();
    bytes[12] |= 1 << 5;
    let error = Reader::new(&bytes[..]).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("archive flags", _)));
}

#[test]
fn rejects_encrypted_headers() {
    let mut bytes = sample();
    bytes[12] |= 1;
    let error = Reader::new(&bytes[..]).expect_err("error");

    assert!(matches!(error, ReadError::Unsupported(_)));
}

#[test]
fn rejects_a_short_header() {
    let mut bytes = sample();
    bytes[20..24].copy_from_slice(&35u32.to_le_bytes());
    let error = Reader::new(&bytes[..]).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("header length", 35)));
}

#[test]
fn rejects_a_header_crc_mismatch() {
    let mut bytes = sample();
    bytes[32] ^= 1;
    let error = Reader::new(&bytes[..]).expect_err("error");

    assert!(matches!(error, ReadError::CrcMismatch("header", ..)));
}

#[test]
fn rejects_a_truncated_preamble() {
    let bytes = sample();
    let error = Reader::new(&bytes[..10]).expect_err("error");

    assert!(matches!(error, ReadError::Io(_)));
}

#[test]
fn rejects_a_truncated_header() {
    let bytes = sample();
    let error = Reader::new(&bytes[..40]).expect_err("error");

    assert!(matches!(error, ReadError::Io(_)));
}

#[test]
fn rejects_a_zero_block_size() {
    let mut bytes = sample();
    bytes[56..60].copy_from_slice(&0u32.to_le_bytes());
    fix_header_crc(&mut bytes);
    let error = Reader::new(&bytes[..]).expect_err("error");

    assert!(matches!(error, ReadError::Invalid("block size", 0)));
}

#[test]
fn accepts_an_unknown_default_codec() {
    let mut bytes = sample();
    bytes[60] = 9;
    fix_header_crc(&mut bytes);
    let mut reader = open(&bytes);

    assert!(reader.header().default_codec.is_none());
    assert!(reader.next_block().expect("block").is_some());
}

#[test]
fn ignores_the_index_codec_while_streaming() {
    let mut bytes = sample();
    bytes[64] = 1;
    fix_header_crc(&mut bytes);
    let mut reader = open(&bytes);
    let block = reader.next_block().expect("block").expect("data");

    assert_eq!(block.data, b"hello");
    assert!(reader.next_block().expect("index").is_none());
}
