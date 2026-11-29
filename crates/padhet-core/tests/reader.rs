use padhet_core::Codec;
use padhet_core::format::{Reader, WriteOptions, Writer};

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
        .add_file("docs/readme.txt", b"hello reader")
        .expect("file");
    writer.finish().expect("finish")
}

#[test]
fn reads_a_compressed_file_from_the_public_writer() {
    let bytes = written_archive();
    let mut reader = Reader::new(bytes.as_slice()).expect("reader");
    assert_eq!(reader.header().default_codec, Some(Codec::Balanced));
    let block = reader.next_block().expect("block").expect("data");

    assert_eq!(block.data, b"hello reader");
    assert!(block.is_last);
}

#[test]
fn stops_at_the_index() {
    let bytes = written_archive();
    let mut reader = Reader::new(bytes.as_slice()).expect("reader");
    assert!(reader.next_block().expect("block").is_some());
    assert!(reader.next_block().expect("index").is_none());
}
