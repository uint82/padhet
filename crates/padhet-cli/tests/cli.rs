use std::fs;
use std::path::Path;

use assert_cmd::Command;
use padhet_core::format::{FORMAT_MAJOR, FORMAT_MINOR};
use predicates::prelude::*;

fn pdh() -> Command {
    let mut command = Command::cargo_bin("pdh").expect("pdh binary");
    // Keep assertions readable unless a test forces color.
    command.env_remove("CLICOLOR_FORCE");
    command.env_remove("CLICOLOR");
    command.env_remove("NO_COLOR");
    command
}

fn pdh_in(dir: &Path) -> Command {
    let mut command = pdh();
    command.current_dir(dir);
    command
}

#[test]
fn help_exits_zero_and_writes_stdout() {
    pdh()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("Usage:"))
        .stderr(predicate::str::is_empty());
}

#[test]
fn help_has_no_ansi_when_stdout_is_not_a_terminal() {
    pdh()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("\u{1b}[").not());
}

#[test]
fn help_uses_ansi_when_color_is_forced() {
    pdh()
        .env("CLICOLOR_FORCE", "1")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("\u{1b}["));
}

#[test]
fn version_reports_crate_and_format_versions() {
    let format_version = format!("format {FORMAT_MAJOR}.{FORMAT_MINOR}");

    pdh()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")))
        .stdout(predicate::str::contains(format_version))
        .stderr(predicate::str::is_empty());
}

#[test]
fn missing_subcommand_is_a_usage_error() {
    pdh()
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("Usage:"));
}

#[test]
fn unknown_subcommand_is_a_usage_error() {
    pdh()
        .arg("nope")
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("unrecognized subcommand"));
}

#[test]
fn subcommand_help_exits_zero_without_required_arguments() {
    pdh()
        .args(["create", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Usage:"))
        .stdout(predicate::str::contains("<ARCHIVE> <PATHS>..."))
        .stderr(predicate::str::is_empty());
}

#[test]
fn create_without_paths_is_a_usage_error() {
    pdh()
        .args(["create", "out.pdh"])
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("required"));
}

#[test]
fn every_command_reports_that_it_is_not_implemented() {
    let cases: &[(&str, &[&str])] = &[
        ("create", &["out.pdh", "file.txt"]),
        ("extract", &["in.pdh"]),
        ("list", &["in.pdh"]),
        ("test", &["in.pdh"]),
        ("info", &["in.pdh"]),
    ];

    for &(name, args) in cases {
        pdh()
            .arg(name)
            .args(args)
            .assert()
            .code(6)
            .stdout(predicate::str::is_empty())
            .stderr(predicate::str::contains(format!(
                "{name} is not implemented yet"
            )));
    }
}

#[test]
fn command_aliases_are_accepted() {
    let cases: &[(&[&str], &str)] = &[
        (&["c", "out.pdh", "file.txt"], "create"),
        (&["a", "out.pdh", "file.txt"], "create"),
        (&["x", "in.pdh"], "extract"),
        (&["l", "in.pdh"], "list"),
        (&["t", "in.pdh"], "test"),
    ];

    for &(args, name) in cases {
        pdh()
            .args(args)
            .assert()
            .code(6)
            .stderr(predicate::str::contains(format!(
                "{name} is not implemented yet"
            )));
    }
}

#[test]
fn create_in_a_temporary_directory_writes_no_archive() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("input.txt"), b"hello").expect("input file");
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "out.pdh", "input.txt"])
        .assert()
        .code(6)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("create is not implemented yet"));

    assert!(!archive.exists());
}

#[test]
fn create_accepts_paths_with_spaces() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("input file.txt"), b"hello").expect("input file");

    pdh_in(dir.path())
        .args(["create", "out file.pdh", "input file.txt"])
        .assert()
        .code(6)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("create is not implemented yet"));
}

#[test]
fn extract_in_a_temporary_directory_writes_no_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::write(dir.path().join("archive.pdh"), b"not an archive").expect("archive");
    let entries = fs::read_dir(dir.path()).expect("temp dir").count();

    pdh_in(dir.path())
        .args(["extract", "archive.pdh"])
        .assert()
        .code(6)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("extract is not implemented yet"));

    assert_eq!(fs::read_dir(dir.path()).expect("temp dir").count(), entries);
}

#[test]
fn list_leaves_the_archive_untouched() {
    let dir = tempfile::tempdir().expect("temp dir");
    let archive = dir.path().join("archive.pdh");
    fs::write(&archive, "original").expect("archive");

    pdh_in(dir.path())
        .args(["list", "archive.pdh"])
        .assert()
        .code(6)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("list is not implemented yet"));

    assert_eq!(
        fs::read_to_string(&archive).expect("read archive"),
        "original"
    );
}
