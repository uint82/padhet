use padhet_core::format::DEFAULT_BLOCK_SIZE;

use super::*;

fn summary() -> Summary {
    Summary {
        archive_id: [0xab; 16],
        created_unix_ms: 0,
        block_size: DEFAULT_BLOCK_SIZE,
        codec: Some(Codec::Balanced),
        filter: 0,
        level: 0,
        metadata_version: 1,
        index_codec: 0,
        entry_count: 2,
        total_size: 11,
    }
}

#[test]
fn format_uuid_uses_canonical_hyphens() {
    let id = [
        0x55, 0x0e, 0x84, 0x00, 0xe2, 0x9b, 0x41, 0xd4, 0xa7, 0x16, 0x44, 0x66, 0x55, 0x44, 0x00,
        0x00,
    ];

    assert_eq!(format_uuid(&id), "550e8400-e29b-41d4-a716-446655440000");
}

#[test]
fn codec_name_covers_every_supported_codec() {
    assert_eq!(codec_name(Some(Codec::Store)), "store");
    assert_eq!(codec_name(Some(Codec::Fast)), "fast");
    assert_eq!(codec_name(Some(Codec::Balanced)), "balanced");
    assert_eq!(codec_name(None), "unknown");
}

#[test]
fn filter_name_covers_known_filters() {
    assert_eq!(filter_name(0), "none");
    assert_eq!(filter_name(1), "x86_bcj");
    assert_eq!(filter_name(2), "delta");
    assert_eq!(filter_name(3), "unknown");
}

#[test]
fn index_codec_name_covers_known_codecs() {
    assert_eq!(index_codec_name(0), "store");
    assert_eq!(index_codec_name(1), "fast");
    assert_eq!(index_codec_name(2), "balanced");
    assert_eq!(index_codec_name(3), "max");
    assert_eq!(index_codec_name(4), "unknown");
}

#[test]
fn write_summary_prints_every_field() {
    let mut output = Vec::new();
    write_summary(&summary(), &mut output).expect("write summary");
    let expected = "\
archive id: abababab-abab-abab-abab-abababababab
created: 1970-01-01T00:00:00.000Z
block size: 8388608 bytes
default codec: balanced
default filter: none
default level: 0
metadata version: 1
index codec: store
entries: 2
total size: 11 bytes
";

    assert_eq!(String::from_utf8(output).expect("utf-8"), expected);
}
