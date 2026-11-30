use std::fs::{self, File};
use std::path::Path;

use padhet_core::Codec;
use padhet_core::format::{DEFAULT_BLOCK_SIZE, Entry, EntryType, RandomAccessReader};
use predicates::prelude::*;

mod common;

use common::pdh_in;

fn entries(archive: &Path) -> Vec<Entry> {
    let reader = RandomAccessReader::new(File::open(archive).unwrap()).unwrap();
    reader.entries().to_vec()
}

fn read_file(archive: &Path, path: &str) -> Vec<u8> {
    let mut reader = RandomAccessReader::new(File::open(archive).unwrap()).unwrap();
    let index = reader.entry_index(path).unwrap();
    reader.read_entry(index).unwrap()
}

#[test]
fn create_stores_a_file_with_a_balanced_header() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "out.pdh", "input.txt"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());

    let reader = RandomAccessReader::new(File::open(&archive).unwrap()).unwrap();
    assert_eq!(reader.header().default_codec, Some(Codec::Balanced));
    assert_eq!(reader.header().block_size, DEFAULT_BLOCK_SIZE);
    assert_eq!(reader.header().archive_id[6] & 0xf0, 0x40);
    assert_eq!(reader.header().archive_id[8] & 0xc0, 0x80);
    assert_eq!(reader.entries().len(), 1);
    assert_eq!(reader.entries()[0].path, "input.txt");
    assert_eq!(reader.entries()[0].entry_type, EntryType::File);
    drop(reader);
    assert_eq!(read_file(&archive, "input.txt"), b"hello");
}

#[test]
fn create_uses_store_mode_when_requested() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "--mode", "store", "out.pdh", "input.txt"])
        .assert()
        .success();

    let reader = RandomAccessReader::new(File::open(&archive).unwrap()).unwrap();
    assert_eq!(reader.header().default_codec, Some(Codec::Store));
}

#[test]
fn create_rejects_max_mode() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "--mode", "max", "out.pdh", "input.txt"])
        .assert()
        .code(6)
        .stderr(predicate::str::contains("max mode"));

    assert!(!archive.exists());
}

#[test]
fn create_refuses_to_overwrite_without_force() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");
    fs::write(&archive, b"old").unwrap();

    pdh_in(dir.path())
        .args(["create", "out.pdh", "input.txt"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("--force"));

    assert_eq!(fs::read(&archive).unwrap(), b"old");
}

#[test]
fn create_replaces_an_existing_archive_with_force() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");
    fs::write(&archive, b"old").unwrap();

    pdh_in(dir.path())
        .args(["create", "--force", "out.pdh", "input.txt"])
        .assert()
        .success();

    assert_eq!(read_file(&archive, "input.txt"), b"hello");
}

#[test]
fn create_stores_paths_relative_to_the_working_directory() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), b"a").unwrap();
    fs::create_dir(dir.path().join("z")).unwrap();
    fs::write(dir.path().join("z").join("b.txt"), b"b").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "out.pdh", "z", "a.txt"])
        .assert()
        .success();

    let paths = entries(&archive)
        .into_iter()
        .map(|entry| entry.path)
        .collect::<Vec<_>>();
    assert_eq!(paths, ["a.txt", "z", "z/b.txt"]);
}

#[test]
fn create_normalizes_paths_to_nfc() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("cafe\u{301}.txt"), b"x").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "out.pdh", "."])
        .assert()
        .success();

    let entries = entries(&archive);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "caf\u{e9}.txt");
}

#[test]
fn create_rejects_parent_components() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "out.pdh", "../input.txt"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(".."));

    assert!(!archive.exists());
}

#[test]
fn create_rejects_a_directory_archive_path() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    fs::create_dir(dir.path().join("out.pdh")).unwrap();

    pdh_in(dir.path())
        .args(["create", "--force", "out.pdh", "input.txt"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("directory"));
}

#[test]
fn create_accepts_repeated_inputs_once() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "out.pdh", "input.txt", "input.txt"])
        .assert()
        .success();

    assert_eq!(entries(&archive).len(), 1);
}

#[cfg(unix)]
#[test]
fn create_skips_special_files() {
    use std::os::unix::net::UnixListener;

    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let _listener = UnixListener::bind(dir.path().join("socket")).unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "out.pdh", "."])
        .assert()
        .success()
        .stderr(predicate::str::contains("skipping special file"));

    let entries = entries(&archive);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "input.txt");
}
