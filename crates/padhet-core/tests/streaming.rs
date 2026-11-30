use std::io::{self, Cursor, Read};

use padhet_core::Codec;
use padhet_core::format::{RandomAccessReader, WriteOptions, Writer};

const ARCHIVE_ID: [u8; 16] = [0x24; 16];

struct Trickle<'a> {
    data: &'a [u8],
}

impl Read for Trickle<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(self.data.len()).min(3);
        buf[..len].copy_from_slice(&self.data[..len]);
        self.data = &self.data[len..];
        Ok(len)
    }
}

#[test]
fn streams_a_file_from_a_reader() {
    let data = b"streamed through small reads";
    let options = WriteOptions {
        archive_id: ARCHIVE_ID,
        created_unix_ms: 1,
        block_size: 4,
        codec: Codec::Balanced,
    };
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    writer
        .add_file_from_reader("file.txt", data.len() as u64, Trickle { data: &data[..] })
        .expect("file");
    let bytes = writer.finish().expect("finish");

    let mut reader = RandomAccessReader::new(Cursor::new(bytes.as_slice())).expect("reader");
    let index = reader.entry_index("file.txt").expect("index");

    assert_eq!(reader.read_entry(index).expect("entry"), &data[..]);
}
