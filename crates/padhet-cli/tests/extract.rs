use std::fs;
use std::path::Path;

use predicates::prelude::*;

mod common;

use common::pdh_in;

fn create_archive(dir: &Path, archive: &str, paths: &[&str]) {
    pdh_in(dir)
        .arg("create")
        .arg(archive)
        .args(paths)
        .assert()
        .success();
}

#[test]
fn extract_writes_files_below_the_selected_directory() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("input.txt"), b"hello").expect("input file");
    create_archive(dir.path(), "archive.pdh", &["input.txt"]);
    fs::create_dir(dir.path().join("out")).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::is_empty());

    assert_eq!(
        fs::read(dir.path().join("out/input.txt")).expect("output file"),
        b"hello"
    );
}

#[test]
fn extract_skips_existing_files_by_default_and_warns() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("input.txt"), b"new").expect("input file");
    create_archive(dir.path(), "archive.pdh", &["input.txt"]);
    fs::write(dir.path().join("input.txt"), b"old").expect("existing file");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh"])
        .assert()
        .success()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("skipped existing destination"));

    assert_eq!(
        fs::read(dir.path().join("input.txt")).expect("input file"),
        b"old"
    );
}

#[test]
fn extract_replaces_existing_files_when_requested() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("input.txt"), b"new").expect("input file");
    create_archive(dir.path(), "archive.pdh", &["input.txt"]);
    fs::write(dir.path().join("input.txt"), b"old").expect("existing file");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "--overwrite", "always"])
        .assert()
        .success()
        .stderr(predicate::str::is_empty());

    assert_eq!(
        fs::read(dir.path().join("input.txt")).expect("input file"),
        b"new"
    );
}

#[test]
fn extract_skips_when_ask_has_no_terminal() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("input.txt"), b"new").expect("input file");
    create_archive(dir.path(), "archive.pdh", &["input.txt"]);
    fs::write(dir.path().join("input.txt"), b"old").expect("existing file");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "--overwrite", "ask"])
        .assert()
        .success()
        .stderr(predicate::str::contains("skipped existing destination"));

    assert_eq!(
        fs::read(dir.path().join("input.txt")).expect("input file"),
        b"old"
    );
}

#[test]
fn extract_rejects_selected_entries() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("input.txt"), b"hello").expect("input file");
    create_archive(dir.path(), "archive.pdh", &["input.txt"]);

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "input.txt"])
        .assert()
        .code(6)
        .stderr(predicate::str::contains("not implemented"));
}

#[test]
fn extract_cleans_up_after_a_type_conflict() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("a_file"), b"data").expect("first file");
    fs::write(dir.path().join("z"), b"data").expect("second file");
    create_archive(dir.path(), "archive.pdh", &["a_file", "z"]);
    fs::create_dir(dir.path().join("out")).expect("output directory");
    fs::create_dir(dir.path().join("out/z")).expect("blocking directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("already exists"));

    assert!(!dir.path().join("out/a_file").exists());
    assert!(dir.path().join("out/z").is_dir());
}

#[cfg(unix)]
#[test]
fn extract_preserves_mode_when_requested() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("input.txt");
    fs::write(&input, b"hello").expect("input file");
    fs::set_permissions(&input, fs::Permissions::from_mode(0o751)).expect("mode");
    create_archive(dir.path(), "archive.pdh", &["input.txt"]);
    fs::create_dir(dir.path().join("out")).expect("output directory");

    pdh_in(dir.path())
        .args(["extract", "archive.pdh", "-C", "out", "--preserve", "mode"])
        .assert()
        .success();

    let mode = fs::metadata(dir.path().join("out/input.txt"))
        .expect("output file")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o751);
}
