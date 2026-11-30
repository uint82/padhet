use std::fs;
use std::path::{Path, PathBuf};

use padhet_core::Codec;
use padhet_core::format::{DEFAULT_BLOCK_SIZE, Metadata, WriteOptions, Writer};
use predicates::prelude::*;

mod common;

use common::pdh_in;

const FIRST_PAYLOAD_OFFSET: usize = 32 + 36 + 24;

fn write_archive(dir: &Path, codec: Codec, add: impl FnOnce(&mut Writer<Vec<u8>>)) -> PathBuf {
    let options = WriteOptions {
        archive_id: [0x66; 16],
        created_unix_ms: 0,
        block_size: DEFAULT_BLOCK_SIZE,
        codec,
    };
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    add(&mut writer);
    let bytes = writer.finish().expect("finish");
    let path = dir.join("archive.pdh");
    fs::write(&path, bytes).expect("archive");
    path
}

fn assert_empty_dir(path: &Path) {
    assert!(fs::read_dir(path).expect("read dir").next().is_none());
}

#[test]
fn extract_writes_nothing_for_an_empty_archive() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_archive(dir.path(), Codec::Store, |_| {});
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());

    assert_empty_dir(&out);
}

#[test]
fn extract_round_trips_spaces_and_unicode_paths() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir(dir.path().join("space dir")).expect("space directory");
    fs::write(dir.path().join("space dir/file name.txt"), b"space").expect("space file");
    fs::write(dir.path().join("caf\u{e9}.txt"), b"unicode").expect("unicode file");
    pdh_in(dir.path())
        .args(["create", "archive.pdh", "."])
        .assert()
        .success();
    let out = dir.path().join("out dir");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out dir"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());

    assert_eq!(
        fs::read(out.join("space dir/file name.txt")).expect("space file"),
        b"space"
    );
    assert_eq!(
        fs::read(out.join("caf\u{e9}.txt")).expect("unicode file"),
        b"unicode"
    );
}

#[test]
fn extract_rejects_a_parent_component_without_writing() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_archive(dir.path(), Codec::Store, |writer| {
        writer.add_file("../escape", b"data").expect("file");
    });
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("unsafe path"));

    assert!(!dir.path().join("escape").exists());
    assert_empty_dir(&out);
}

#[test]
fn extract_rejects_an_absolute_entry_path_without_writing() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_archive(dir.path(), Codec::Store, |writer| {
        writer.add_file("/escape", b"data").expect("file");
    });
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("unsafe path"));

    assert_empty_dir(&out);
}

#[cfg(windows)]
#[test]
fn extract_rejects_a_windows_reserved_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_archive(dir.path(), Codec::Store, |writer| {
        writer.add_file("CON", b"data").expect("file");
    });
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("Windows reserved name"));

    assert_empty_dir(&out);
}

#[test]
fn extract_rejects_a_symlink_that_escapes_the_root() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_archive(dir.path(), Codec::Store, |writer| {
        writer
            .add_symlink("link", "../escape", Metadata::default())
            .expect("symlink");
    });
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("unsafe link"));

    assert!(!out.join("link").exists());
}

#[test]
fn extract_rejects_a_hardlink_that_targets_outside_the_root() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_archive(dir.path(), Codec::Store, |writer| {
        writer
            .add_hardlink("link", "../target", Metadata::default())
            .expect("hardlink");
    });
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("unsafe link"));

    assert!(!out.join("link").exists());
}

#[test]
fn extract_rejects_duplicate_entries_without_writing() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_archive(dir.path(), Codec::Store, |writer| {
        writer.add_file("same", b"one").expect("first");
        writer.add_file("same", b"two").expect("second");
    });
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("duplicate entry path"));

    assert_empty_dir(&out);
}

#[test]
fn extract_rejects_a_truncated_archive_without_writing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = write_archive(dir.path(), Codec::Store, |writer| {
        writer.add_file("file", b"data").expect("file");
    });
    let mut bytes = fs::read(&archive).expect("archive");
    bytes.truncate(bytes.len() - 1);
    fs::write(&archive, bytes).expect("truncated archive");
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty().not());

    assert_empty_dir(&out);
}

#[test]
fn extract_cleans_up_when_entry_data_is_corrupt() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = write_archive(dir.path(), Codec::Store, |writer| {
        writer.add_file("a/b", b"data").expect("file");
    });
    let mut bytes = fs::read(&archive).expect("archive");
    bytes[FIRST_PAYLOAD_OFFSET] ^= 0xff;
    fs::write(&archive, bytes).expect("corrupt archive");
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(3)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("CRC32C mismatch"));

    assert_empty_dir(&out);
}

#[test]
fn extract_reports_a_safety_limit_with_code_seven() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = vec![0; 256 * 1024];
    write_archive(dir.path(), Codec::Balanced, |writer| {
        writer.add_file("bomb", &data).expect("file");
    });
    let out = dir.path().join("out");
    fs::create_dir(&out).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(7)
        .stdout(predicate::str::is_empty())
        .stderr(
            predicate::str::contains("safety limit exceeded")
                .and(predicate::str::contains("expansion ratio")),
        );

    assert_empty_dir(&out);
}
