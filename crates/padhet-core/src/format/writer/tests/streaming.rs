use std::io::{self, Cursor, Read};

use super::*;

fn options_with_block_size(codec: Codec, block_size: u32) -> WriteOptions {
    let mut options = options(codec);
    options.block_size = block_size;
    options
}

fn streamed(options: WriteOptions, path: &str, size: u64, data: &[u8]) -> Vec<u8> {
    archive_with(options, |writer| {
        writer
            .add_file_from_reader(path, size, Cursor::new(data))
            .expect("file");
    })
}

fn sliced(options: WriteOptions, path: &str, data: &[u8]) -> Vec<u8> {
    archive_with(options, |writer| {
        writer.add_file(path, data).expect("file");
    })
}

struct Trickle<'a> {
    data: &'a [u8],
}

impl Read for Trickle<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(self.data.len()).min(1);
        buf[..len].copy_from_slice(&self.data[..len]);
        self.data = &self.data[len..];
        Ok(len)
    }
}

struct BlockReader<'a> {
    data: &'a [u8],
    block_size: usize,
}

impl Read for BlockReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        assert!(buf.len() <= self.block_size);
        let len = buf.len().min(self.data.len());
        buf[..len].copy_from_slice(&self.data[..len]);
        self.data = &self.data[len..];
        Ok(len)
    }
}

#[test]
fn streaming_matches_slice_input_at_block_boundaries() {
    for codec in [Codec::Store, Codec::Balanced] {
        for len in [0, 1, 3, 4, 5, 9] {
            let data = vec![7; len];
            let expected = sliced(options_with_block_size(codec, 4), "f", &data);
            let actual = streamed(options_with_block_size(codec, 4), "f", len as u64, &data);

            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn streaming_reads_only_the_declared_size() {
    let data = b"hello extra";
    let expected = sliced(options_with_block_size(Codec::Store, 4), "f", &data[..5]);
    let actual = streamed(options_with_block_size(Codec::Store, 4), "f", 5, data);

    assert_eq!(actual, expected);
}

#[test]
fn streaming_handles_partial_reads() {
    let data = b"hello";
    let expected = sliced(options_with_block_size(Codec::Store, 2), "f", data);
    let actual = archive_with(options_with_block_size(Codec::Store, 2), |writer| {
        writer
            .add_file_from_reader("f", data.len() as u64, Trickle { data: &data[..] })
            .expect("file");
    });

    assert_eq!(actual, expected);
}

#[test]
fn streaming_reads_at_most_one_block_at_a_time() {
    let data = [7; 10];
    let mut writer =
        Writer::new(Vec::new(), options_with_block_size(Codec::Store, 4)).expect("writer");
    writer
        .add_file_from_reader(
            "f",
            data.len() as u64,
            BlockReader {
                data: &data[..],
                block_size: 4,
            },
        )
        .expect("file");
    writer.finish().expect("finish");
}

#[test]
fn streaming_rejects_sizes_that_need_too_many_extents() {
    let mut options = options(Codec::Store);
    options.block_size = MAX_BLOCK_SIZE;
    let size = u64::from(MAX_BLOCK_SIZE) * (u64::from(u32::MAX) + 1);
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    let error = writer
        .add_file_from_reader("f", size, Cursor::new([]))
        .expect_err("error");

    assert!(matches!(error, WriteError::TooLarge("extent count")));
}

#[test]
fn streaming_rejects_a_short_reader() {
    let mut writer = Writer::new(Vec::new(), options(Codec::Store)).expect("writer");
    let error = writer
        .add_file_from_reader("f", 5, Cursor::new(b"abc"))
        .expect_err("error");

    assert!(matches!(
        error,
        WriteError::Io(error) if error.kind() == io::ErrorKind::UnexpectedEof
    ));
}

#[test]
fn streaming_writes_file_metadata() {
    let metadata = Metadata {
        mode: 0o640,
        uid: Some(1),
        gid: Some(2),
        mtime_ms: 3,
    };
    let bytes = archive_with(options(Codec::Store), |writer| {
        writer
            .add_file_from_reader_with_metadata("f", 5, Cursor::new(b"hello"), metadata)
            .expect("file");
    });
    let record = records(&bytes);

    assert_eq!(u32_at(record, 6), metadata.mode);
    assert_eq!(u32_at(record, 10), 1);
    assert_eq!(u32_at(record, 14), 2);
    assert_eq!(i64_at(record, 18), 3);
    assert_eq!(u64_at(record, 26), 5);
}
