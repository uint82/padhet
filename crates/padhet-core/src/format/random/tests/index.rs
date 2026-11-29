use super::*;

#[test]
fn rejects_a_bad_footer_magic() {
    let mut bytes = sample();
    let len = bytes.len();
    bytes[len - 1] ^= 1;
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("footer magic", _)));
}

#[test]
fn rejects_a_footer_crc_mismatch() {
    let mut bytes = sample();
    let footer = bytes.len() - FOOTER_LEN;
    bytes[footer] ^= 1;
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::CrcMismatch("footer", ..)));
}

#[test]
fn rejects_a_bad_index_magic() {
    let mut bytes = sample();
    let index = index_offset(&bytes);
    bytes[index] ^= 1;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("index magic", _)));
}

#[test]
fn rejects_an_unknown_index_version() {
    let mut bytes = sample();
    let index = index_offset(&bytes);
    bytes[index + 4] = 1;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Unsupported("index version")));
}

#[test]
fn rejects_unknown_index_flags() {
    let mut bytes = sample();
    let index = index_offset(&bytes);
    bytes[index + 7] = 0x80;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("index flags", _)));
}

#[test]
fn rejects_a_manifest_index() {
    let mut bytes = sample();
    let index = index_offset(&bytes);
    bytes[index + 6] = 1;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Unsupported("manifest")));
}

#[test]
fn rejects_a_mismatched_entry_count() {
    let mut bytes = sample();
    let index = index_offset(&bytes);
    let count = u64_at(&bytes, index + 8) + 1;
    bytes[index + 8..index + 16].copy_from_slice(&count.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("entry count", _)));
}

#[test]
fn rejects_an_entry_count_above_the_limit() {
    let mut bytes = sample();
    let index = index_offset(&bytes);
    let count = u64::from(u32::MAX) + 1;
    bytes[index + 8..index + 16].copy_from_slice(&count.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::TooLarge("entry count")));
}

#[test]
fn rejects_an_entry_count_larger_than_the_records() {
    let mut bytes = sample();
    let index = index_offset(&bytes);
    let records_len = u64_at(&bytes, index + 16) as usize;
    let count = (records_len / 58 + 1) as u64;
    bytes[index + 8..index + 16].copy_from_slice(&count.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let footer = bytes.len() - FOOTER_LEN;
    bytes[footer + 16..footer + 24].copy_from_slice(&count.to_le_bytes());
    refresh_footer_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("entry count", _)));
}

#[test]
fn rejects_a_truncated_record() {
    let mut bytes = sample();
    let record = second_record_offset(&bytes);
    bytes[record + 50..record + 54].copy_from_slice(&100u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("index record", _)));
}

#[test]
fn rejects_record_bytes_that_do_not_match_the_entry_count() {
    let mut bytes = sample();
    let index = index_offset(&bytes);
    bytes[index + 8..index + 16].fill(0);
    refresh_index_crc(&mut bytes);
    let footer = bytes.len() - FOOTER_LEN;
    bytes[footer + 16..footer + 24].fill(0);
    refresh_footer_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("index records", 0)));
}

#[test]
fn rejects_an_unsupported_index_codec() {
    let mut bytes = sample();
    bytes[64] = 1;
    refresh_header_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Unsupported("index codec")));
}

#[test]
fn rejects_an_index_offset_before_the_blocks() {
    let mut bytes = sample();
    let footer = bytes.len() - FOOTER_LEN;
    bytes[footer..footer + 8].copy_from_slice(&67u64.to_le_bytes());
    refresh_footer_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("index offset", 67)));
}

#[test]
fn rejects_an_index_that_does_not_end_at_the_footer() {
    let mut bytes = sample();
    let footer = bytes.len() - FOOTER_LEN;
    let len = u64_at(&bytes, footer + 8) - 1;
    bytes[footer + 8..footer + 16].copy_from_slice(&len.to_le_bytes());
    refresh_footer_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("index length", _)));
}
