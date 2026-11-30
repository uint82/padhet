use std::fs;
use std::path::Path;
use std::process::Stdio;

use padhet_core::Codec;
use padhet_core::format::{DEFAULT_BLOCK_SIZE, Metadata, WriteOptions, Writer};
use predicates::prelude::*;

mod common;

use common::pdh_in;

const FOOTER_LEN: usize = 40;

fn metadata(mode: u32, mtime_ms: i64) -> Metadata {
    Metadata {
        mode,
        uid: Some(1000),
        gid: Some(1000),
        mtime_ms,
    }
}

fn write_archive(path: &Path, build: impl FnOnce(&mut Writer<Vec<u8>>)) {
    let mut writer = Writer::new(
        Vec::new(),
        WriteOptions {
            archive_id: [0; 16],
            created_unix_ms: 0,
            block_size: DEFAULT_BLOCK_SIZE,
            codec: Codec::Store,
        },
    )
    .expect("writer");
    build(&mut writer);
    let bytes = writer.finish().expect("finish");
    fs::write(path, bytes).expect("write archive");
}

fn write_sample_archive(path: &Path) {
    write_archive(path, |writer| {
        writer
            .add_directory_with_metadata("src", metadata(0o755, 0))
            .expect("directory");
        writer
            .add_file_with_metadata("src/main.rs", b"hello", metadata(0o644, 1_700_000_000_000))
            .expect("file");
        writer
            .add_symlink("link", "src/main.rs", metadata(0o777, -1_000))
            .expect("symlink");
        writer
            .add_hardlink("copy", "src/main.rs", metadata(0o644, 0))
            .expect("hardlink");
    });
}

#[test]
fn list_prints_entries_in_index_order() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_sample_archive(&archive);
    let expected = "\
drwxr-xr-x            0 1970-01-01T00:00:00.000Z src/
-rw-r--r--            5 2023-11-14T22:13:20.000Z src/main.rs
lrwxrwxrwx            0 1969-12-31T23:59:59.000Z link -> src/main.rs
-rw-r--r--            0 1970-01-01T00:00:00.000Z copy -> src/main.rs
";

    pdh_in(dir.path())
        .args(["list", "archive.pdh"])
        .assert()
        .success()
        .stdout(expected)
        .stderr(predicate::str::is_empty());
}

#[test]
fn list_json_prints_one_object_per_entry() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_sample_archive(&archive);
    let expected = concat!(
        r#"{"schema":1,"path":"src","type":"directory","size":0,"mode":493,"mtime":"1970-01-01T00:00:00.000Z","uid":1000,"gid":1000,"link_target":null}"#,
        "\n",
        r#"{"schema":1,"path":"src/main.rs","type":"file","size":5,"mode":420,"mtime":"2023-11-14T22:13:20.000Z","uid":1000,"gid":1000,"link_target":null}"#,
        "\n",
        r#"{"schema":1,"path":"link","type":"symlink","size":0,"mode":511,"mtime":"1969-12-31T23:59:59.000Z","uid":1000,"gid":1000,"link_target":"src/main.rs"}"#,
        "\n",
        r#"{"schema":1,"path":"copy","type":"hardlink","size":0,"mode":420,"mtime":"1970-01-01T00:00:00.000Z","uid":1000,"gid":1000,"link_target":"src/main.rs"}"#,
        "\n",
    );

    pdh_in(dir.path())
        .args(["list", "--json", "archive.pdh"])
        .assert()
        .success()
        .stdout(expected)
        .stderr(predicate::str::is_empty());
}

#[test]
fn list_json_writes_null_for_unknown_owners() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_archive(&archive, |writer| {
        writer.add_file("plain.txt", b"x").expect("file");
    });

    pdh_in(dir.path())
        .args(["list", "--json", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::contains(r#""uid":null,"gid":null"#))
        .stderr(predicate::str::is_empty());
}

#[test]
fn list_prints_nothing_for_an_empty_archive() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_archive(&archive, |_| {});

    pdh_in(dir.path())
        .args(["list", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());
    pdh_in(dir.path())
        .args(["list", "--json", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());
}

#[test]
fn list_escapes_control_characters_in_paths() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_archive(&archive, |writer| {
        writer.add_file("line\nbreak", b"x").expect("file");
    });

    pdh_in(dir.path())
        .args(["list", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::contains(r"line\nbreak"))
        .stderr(predicate::str::is_empty());
    pdh_in(dir.path())
        .args(["list", "--json", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::contains(r#""path":"line\nbreak""#))
        .stderr(predicate::str::is_empty());
}

#[test]
fn list_reports_a_missing_archive() {
    let dir = tempfile::tempdir().expect("temp dir");

    pdh_in(dir.path())
        .args(["list", "missing.pdh"])
        .assert()
        .code(5)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("i/o error"));
}

#[test]
fn list_reports_a_bad_magic() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("archive.pdh"), [0; 32]).expect("archive");

    pdh_in(dir.path())
        .args(["list", "archive.pdh"])
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("not a .pdh archive"));
}

#[test]
fn list_reports_an_unsupported_version() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_archive(&archive, |_| {});
    let mut bytes = fs::read(&archive).expect("archive");
    bytes[8..10].copy_from_slice(&1u16.to_le_bytes());
    fs::write(&archive, bytes).expect("archive");

    pdh_in(dir.path())
        .args(["list", "archive.pdh"])
        .assert()
        .code(6)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("format version 1.1"));
}

#[test]
fn list_reports_an_index_crc_mismatch() {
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
        .args(["list", "archive.pdh"])
        .assert()
        .code(3)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("index CRC32C mismatch"));
}

#[test]
fn list_accepts_the_l_alias() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_sample_archive(&archive);

    pdh_in(dir.path())
        .args(["l", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::contains("src/main.rs"));
}

#[test]
fn list_exits_with_io_error_when_stdout_closes_early() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    write_archive(&archive, |writer| {
        for index in 0..20_000 {
            writer
                .add_file(&format!("file{index:05}.txt"), b"")
                .expect("file");
        }
    });
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_pdh"))
        .args(["list", "archive.pdh"])
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("pdh");
    drop(child.stdout.take());
    let output = child.wait_with_output().expect("wait");

    assert_eq!(output.status.code(), Some(5));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked"));
}
