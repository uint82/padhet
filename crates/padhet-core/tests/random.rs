use std::io::Cursor;

use padhet_core::Codec;
use padhet_core::format::{EntryType, RandomAccessReader, WriteOptions, Writer};

const ARCHIVE_ID: [u8; 16] = [0x24; 16];

fn written_archive() -> Vec<u8> {
    let options = WriteOptions {
        archive_id: ARCHIVE_ID,
        created_unix_ms: 1,
        block_size: 1024,
        codec: Codec::Balanced,
    };
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    writer.add_directory("docs").expect("directory");
    writer
        .add_file("docs/readme.txt", b"hello random access")
        .expect("file");
    writer.add_file("other.bin", b"second").expect("file");
    writer.finish().expect("finish")
}

#[test]
fn lists_entries_from_the_public_writer() {
    let bytes = written_archive();
    let reader = RandomAccessReader::new(Cursor::new(bytes.as_slice())).expect("reader");
    let entries = reader.entries();

    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].entry_type, EntryType::Directory);
    assert_eq!(entries[1].path, "docs/readme.txt");
    assert_eq!(entries[2].path, "other.bin");
}

#[test]
fn reads_entries_out_of_order() {
    let bytes = written_archive();
    let mut reader = RandomAccessReader::new(Cursor::new(bytes.as_slice())).expect("reader");
    let last = reader.entry_index("other.bin").expect("index");
    let first = reader.entry_index("docs/readme.txt").expect("index");

    assert_eq!(reader.read_entry(last).expect("last"), b"second");
    assert_eq!(
        reader.read_entry(first).expect("first"),
        b"hello random access"
    );
}

#[test]
fn reading_a_directory_returns_no_data() {
    let bytes = written_archive();
    let mut reader = RandomAccessReader::new(Cursor::new(bytes.as_slice())).expect("reader");
    let index = reader.entry_index("docs").expect("index");

    assert!(reader.read_entry(index).expect("directory").is_empty());
}
