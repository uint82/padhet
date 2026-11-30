use std::fs;
use std::path::Path;

use padhet_core::Codec;
use padhet_core::format::{DEFAULT_BLOCK_SIZE, Metadata, WriteOptions, Writer};
use predicates::prelude::*;

mod common;

use common::pdh_in;

const FOOTER_LEN: usize = 40;
// Preamble, archive header, then the first block header.
const FIRST_PAYLOAD_OFFSET: usize = 32 + 36 + 24;

fn write_archive(path: &Path, codec: Codec, build: impl FnOnce(&mut Writer<Vec<u8>>)) {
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
    let bytes = writer.finish().expect("finish");
    fs::write(path, bytes).expect("write archive");
}

fn write_sample_archive(path: &Path) {
    write_archive(path, Codec::Store, |writer| {
        writer.add_directory("src").expect("directory");
        writer.add_file("src/main.rs", b"hello").expect("file");
        writer.add_file("empty", b"").expect("empty file");
        writer
            .add_symlink("link", "src/main.rs", Metadata::default())
            .expect("symlink");
        writer
            .add_hardlink("copy", "src/main.rs", Metadata::default())
            .expect("hardlink");
    });
}

#[test]
fn test_accepts_a_valid_archive() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_sample_archive(&archive);

    pdh_in(dir.path())
        .args(["test", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());
}

#[test]
fn test_accepts_an_empty_archive() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_archive(&archive, Codec::Store, |_| {});

    pdh_in(dir.path())
        .args(["test", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());
}

#[test]
fn test_reports_a_corrupt_block_with_its_entry() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_archive(&archive, Codec::Store, |writer| {
        writer
            .add_symlink("link", "data.bin", Metadata::default())
            .expect("symlink");
        writer.add_file("data.bin", b"hello").expect("file");
    });
    let mut bytes = fs::read(&archive).expect("archive");
    bytes[FIRST_PAYLOAD_OFFSET] ^= 1;
    fs::write(&archive, bytes).expect("archive");

    pdh_in(dir.path())
        .args(["test", "archive.pdh"])
        .assert()
        .code(3)
        .stdout(predicate::str::is_empty())
        .stderr(
            predicate::str::contains("entry 'data.bin'")
                .and(predicate::str::contains("block CRC32C mismatch")),
        );
}

#[test]
fn test_reports_a_corrupt_index() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_sample_archive(&archive);
    let mut bytes = fs::read(&archive).expect("archive");
    let footer_start = bytes.len() - FOOTER_LEN;
    let index_offset = u64::from_le_bytes(
        bytes[footer_start..footer_start + 8]
            .try_into()
            .expect("index offset"),
    ) as usize;
    bytes[index_offset] ^= 0xff;
    fs::write(&archive, bytes).expect("archive");

    pdh_in(dir.path())
        .args(["test", "archive.pdh"])
        .assert()
        .code(3)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("index CRC32C mismatch"));
}

#[test]
fn test_reports_a_missing_archive() {
    let dir = tempfile::tempdir().expect("temp dir");

    pdh_in(dir.path())
        .args(["test", "missing.pdh"])
        .assert()
        .code(5)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("i/o error"));
}

#[test]
fn test_accepts_data_above_the_default_ratio() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    let data = vec![0u8; 1024 * 1024];
    write_archive(&archive, Codec::Fast, |writer| {
        writer.add_file("zeros", &data).expect("file");
    });

    pdh_in(dir.path())
        .args(["test", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());
}

#[test]
fn test_accepts_the_t_alias() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_sample_archive(&archive);

    pdh_in(dir.path())
        .args(["t", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());
}
