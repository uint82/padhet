use std::fs;
use std::path::Path;

use padhet_core::Codec;
use padhet_core::format::{DEFAULT_BLOCK_SIZE, WriteOptions, Writer};
use predicates::prelude::*;

mod common;

use common::pdh_in;

fn write_archive(path: &Path, build: impl FnOnce(&mut Writer<Vec<u8>>)) {
    let mut writer = Writer::new(
        Vec::new(),
        WriteOptions {
            archive_id: [0xab; 16],
            created_unix_ms: 1_700_000_000_000,
            block_size: DEFAULT_BLOCK_SIZE,
            codec: Codec::Balanced,
        },
    )
    .expect("writer");
    build(&mut writer);
    let bytes = writer.finish().expect("finish");
    fs::write(path, bytes).expect("write archive");
}

fn write_sample_archive(path: &Path) {
    write_archive(path, |writer| {
        writer.add_file("a.txt", b"hello").expect("a.txt");
        writer.add_file("b.txt", b"world!").expect("b.txt");
    });
}

#[test]
fn info_prints_header_fields_and_totals() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_sample_archive(&archive);
    let expected = "\
archive id: abababab-abab-abab-abab-abababababab
created: 2023-11-14T22:13:20.000Z
block size: 8388608 bytes
default codec: balanced
default filter: none
default level: 0
metadata version: 1
index codec: store
entries: 2
total size: 11 bytes
";

    pdh_in(dir.path())
        .args(["info", "archive.pdh"])
        .assert()
        .success()
        .stdout(expected)
        .stderr(predicate::str::is_empty());
}

#[test]
fn info_prints_zero_entries_for_an_empty_archive() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_archive(&archive, |_| {});

    pdh_in(dir.path())
        .args(["info", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "entries: 0\ntotal size: 0 bytes\n",
        ))
        .stderr(predicate::str::is_empty());
}

#[test]
fn info_reports_a_missing_archive() {
    let dir = tempfile::tempdir().expect("temp dir");

    pdh_in(dir.path())
        .args(["info", "missing.pdh"])
        .assert()
        .code(5)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("i/o error"));
}

#[test]
fn info_reports_a_bad_magic() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("archive.pdh"), [0; 32]).expect("archive");

    pdh_in(dir.path())
        .args(["info", "archive.pdh"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("not a .pdh archive"));
}

#[test]
fn info_reports_an_unsupported_version() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_sample_archive(&archive);
    let mut bytes = fs::read(&archive).expect("archive");
    bytes[8..10].copy_from_slice(&1u16.to_le_bytes());
    fs::write(&archive, bytes).expect("archive");

    pdh_in(dir.path())
        .args(["info", "archive.pdh"])
        .assert()
        .code(6)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("format version 1.1"));
}
