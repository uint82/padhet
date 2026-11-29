use super::*;
use crate::format::{MAX_TLV_LEN, MAX_XATTR_COUNT, Metadata};

#[test]
fn reads_file_metadata() {
    let metadata = Metadata {
        mode: 0o600,
        uid: Some(1000),
        gid: Some(100),
        mtime_ms: 42,
    };
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_file_with_metadata("a", b"", metadata)
            .expect("file");
    });
    let reader = open(&bytes);

    assert_eq!(reader.entries()[0].metadata, metadata);
}

#[test]
fn reads_unknown_owner_ids_as_none() {
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_file_with_metadata(
                "a",
                b"",
                Metadata {
                    mode: 0o644,
                    uid: None,
                    gid: None,
                    mtime_ms: 0,
                },
            )
            .expect("file");
    });
    let reader = open(&bytes);

    assert_eq!(reader.entries()[0].metadata.uid, None);
    assert_eq!(reader.entries()[0].metadata.gid, None);
}

#[test]
fn reads_metadata_at_field_limits() {
    let metadata = Metadata {
        mode: u32::MAX,
        uid: Some(u32::MAX - 1),
        gid: Some(u32::MAX - 1),
        mtime_ms: i64::MAX,
    };
    let bytes = archive(Codec::Store, 1024, |writer| {
        writer
            .add_file_with_metadata("a", b"", metadata)
            .expect("file");
    });
    let reader = open(&bytes);

    assert_eq!(reader.entries()[0].metadata, metadata);
}

#[test]
fn reads_extreme_timestamps() {
    let times = [i64::MIN, -1, i64::MAX];
    let bytes = archive(Codec::Store, 1024, |writer| {
        for (index, mtime_ms) in times.iter().enumerate() {
            writer
                .add_file_with_metadata(
                    &index.to_string(),
                    b"",
                    Metadata {
                        mtime_ms: *mtime_ms,
                        ..Metadata::default()
                    },
                )
                .expect("file");
        }
    });
    let reader = open(&bytes);
    let actual: Vec<i64> = reader
        .entries()
        .iter()
        .map(|entry| entry.metadata.mtime_ms)
        .collect();

    assert_eq!(actual, times);
}

#[test]
fn rejects_an_unknown_entry_type() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record + 4] = 9;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("entry type", 9)));
}

#[test]
fn rejects_unknown_entry_flags() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record + 5] = 0x80;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("entry flags", _)));
}

#[test]
fn rejects_sparse_entries() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record + 5] = 1;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Unsupported("sparse entries")));
}

#[test]
fn rejects_manifest_hashes() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record + 5] = 2;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Unsupported("manifest hash")));
}

#[test]
fn rejects_a_zero_entry_id() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record..record + 4].fill(0);
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("entry id", 0)));
}

#[test]
fn rejects_duplicate_entry_ids() {
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_file("a", &[]).expect("first");
        writer.add_file("b", &[]).expect("second");
    });
    let first = record_offset(&bytes);
    let second = first + record_len(&bytes, first);
    bytes[second..second + 4].copy_from_slice(&1u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("entry id", 1)));
}

#[test]
fn rejects_an_empty_path() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record + 38..record + 42].fill(0);
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("path length", 0)));
}

#[test]
fn rejects_a_path_outside_the_string_table() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    let strings_len = u64_at(&bytes, index_offset(&bytes) + 24) as u32;
    bytes[record + 34..record + 38].copy_from_slice(&strings_len.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("path range", _)));
}

#[test]
fn rejects_a_non_utf8_path() {
    let mut bytes = sample();
    let strings = strings_offset(&bytes);
    bytes[strings] = 0xff;
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("path encoding", _)));
}

#[test]
fn rejects_a_path_over_the_limit() {
    let long = "a".repeat(MAX_PATH_LEN);
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_file(&long, &[]).expect("long");
        writer.add_file("b", &[]).expect("short");
    });
    let record = record_offset(&bytes);
    let len = (MAX_PATH_LEN + 1) as u32;
    bytes[record + 38..record + 42].copy_from_slice(&len.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::TooLarge("path length")));
}

#[test]
fn rejects_an_entry_size_that_does_not_match_its_extents() {
    let mut bytes = sample();
    let record = second_record_offset(&bytes);
    bytes[record + 26..record + 34].copy_from_slice(&6u64.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("entry size", 6)));
}

#[test]
fn rejects_overlapping_extents() {
    let mut bytes = archive(Codec::Store, 4, |writer| {
        writer.add_file("f", b"hello").expect("file");
    });
    let record = record_offset(&bytes);
    let second = record + 58 + 12;
    bytes[second..second + 4].copy_from_slice(&0u32.to_le_bytes());
    bytes[second + 4..second + 8].copy_from_slice(&3u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(
        error,
        ReadError::Invalid("overlapping extents", 0)
    ));
}

#[test]
fn rejects_zero_length_extents() {
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_file("f", b"hello").expect("file");
    });
    let record = record_offset(&bytes);
    bytes[record + 26..record + 34].fill(0);
    bytes[record + 58 + 8..record + 58 + 12].fill(0);
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("extent length", 0)));
}

#[test]
fn rejects_extents_on_a_directory() {
    let mut bytes = sample();
    let record = record_offset(&bytes);
    bytes[record + 50..record + 54].copy_from_slice(&1u32.to_le_bytes());
    let extents = record + 58;
    bytes[extents..extents + 4].fill(0);
    bytes[extents + 4..extents + 8].fill(0);
    bytes[extents + 8..extents + 12].copy_from_slice(&1u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("extent count", 1)));
}

#[test]
fn rejects_metadata_tlvs_outside_the_record_region() {
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_directory("dir").expect("directory");
    });
    let record = record_offset(&bytes);
    bytes[record + 54..record + 58].copy_from_slice(&1u32.to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::Invalid("metadata TLV", 58)));
}

#[test]
fn rejects_too_many_metadata_tlvs() {
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_directory("dir").expect("directory");
    });
    let record = record_offset(&bytes);
    bytes[record + 54..record + 58].copy_from_slice(&(MAX_XATTR_COUNT + 1).to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::TooLarge("xattr count")));
}

#[test]
fn rejects_a_metadata_tlv_over_the_limit() {
    let mut bytes = archive(Codec::Store, 1024, |writer| {
        writer.add_directory("a").expect("first");
        writer.add_directory("b").expect("second");
    });
    let record = record_offset(&bytes);
    bytes[record + 54..record + 58].copy_from_slice(&1u32.to_le_bytes());
    let tlv = record + 58;
    bytes[tlv + 4..tlv + 8].copy_from_slice(&(MAX_TLV_LEN + 1).to_le_bytes());
    refresh_index_crc(&mut bytes);
    let error = open_error(&bytes);

    assert!(matches!(error, ReadError::TooLarge("metadata TLV")));
}
