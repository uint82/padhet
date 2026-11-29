use super::{decode, encode};
use crate::codec::CodecError;

#[test]
fn encodes_the_input_verbatim() {
    let data = b"raw bytes";
    assert_eq!(encode(data), data);
}

#[test]
fn round_trips_raw_bytes() {
    let data = b"raw bytes";
    assert_eq!(decode(&encode(data), data.len()).unwrap(), data);
}

#[test]
fn round_trips_empty_input() {
    assert!(decode(&encode(b""), 0).unwrap().is_empty());
}

#[test]
fn rejects_a_payload_shorter_than_the_raw_length() {
    assert_eq!(decode(b"abc", 4), Err(CodecError::InvalidStoredLength));
}

#[test]
fn rejects_a_payload_longer_than_the_raw_length() {
    assert_eq!(decode(b"abcde", 4), Err(CodecError::InvalidStoredLength));
}
