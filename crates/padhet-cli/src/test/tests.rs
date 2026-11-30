use std::io::Cursor;

use super::*;
use crate::error::ExitCode;
use padhet_core::Codec;
use padhet_core::format::{DEFAULT_BLOCK_SIZE, Metadata, WriteOptions, Writer};

// Preamble, archive header, then the first block header.
const FIRST_PAYLOAD_OFFSET: usize = 32 + 36 + 24;

fn archive(codec: Codec, build: impl FnOnce(&mut Writer<Vec<u8>>)) -> Vec<u8> {
    let mut writer = Writer::new(
        Vec::new(),
        WriteOptions {
            archive_id: [0; 16],
            created_unix_ms: 0,
            block_size: DEFAULT_BLOCK_SIZE,
            codec,
        },
    )
    .expect("writer");
    build(&mut writer);
    writer.finish().expect("finish")
}

fn open(bytes: &[u8]) -> RandomAccessReader<Cursor<&[u8]>> {
    RandomAccessReader::with_limits(Cursor::new(bytes), NO_LIMITS).expect("reader")
}

#[test]
fn verifying_skips_entries_without_data() {
    let bytes = archive(Codec::Store, |writer| {
        writer.add_directory("dir").expect("directory");
        writer
            .add_symlink("link", "dir", Metadata::default())
            .expect("symlink");
        writer
            .add_hardlink("copy", "dir", Metadata::default())
            .expect("hardlink");
        writer.add_file("data", b"hello").expect("file");
    });
    let mut reader = open(&bytes);

    assert!(verify_entries(&mut reader).is_ok());
}

#[test]
fn verifying_reports_the_entry_path_on_a_corrupt_block() {
    let mut bytes = archive(Codec::Store, |writer| {
        writer.add_file("data.bin", b"hello").expect("file");
    });
    bytes[FIRST_PAYLOAD_OFFSET] ^= 1;
    let mut reader = open(&bytes);
    let error = verify_entries(&mut reader).expect_err("error");

    assert_eq!(error.exit_code(), ExitCode::Integrity);
    assert!(error.to_string().contains("entry 'data.bin'"));
}
