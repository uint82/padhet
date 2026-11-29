use std::io::Cursor;

use padhet_core::Codec;
use padhet_core::format::{RandomAccessReader, ReadError, ReadLimits, WriteOptions, Writer};

#[test]
fn enforces_read_limits_through_the_public_api() {
    let options = WriteOptions {
        archive_id: [0x42; 16],
        created_unix_ms: 0,
        block_size: 1024,
        codec: Codec::Store,
    };
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    writer.add_file("f", b"hello").expect("file");
    let bytes = writer.finish().expect("finish");
    let limits = ReadLimits {
        max_entry_size: Some(4),
        max_ratio: None,
    };
    let mut reader =
        RandomAccessReader::with_limits(Cursor::new(bytes.as_slice()), limits).expect("reader");
    let error = reader.read_entry(0).expect_err("error");

    assert!(matches!(error, ReadError::LimitExceeded("entry size")));
}
