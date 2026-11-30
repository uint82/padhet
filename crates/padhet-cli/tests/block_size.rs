use std::fs::{self, File};

use padhet_core::format::{MAX_BLOCK_SIZE, RandomAccessReader};
use predicates::prelude::*;

mod common;

use common::pdh_in;

#[test]
fn create_uses_the_requested_block_size() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "--block-size", "4MiB", "out.pdh", "input.txt"])
        .assert()
        .success();

    let reader = RandomAccessReader::new(File::open(&archive).unwrap()).unwrap();
    assert_eq!(reader.header().block_size, 4 * 1024 * 1024);
}

#[test]
fn create_accepts_the_maximum_block_size() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "--block-size", "64MiB", "out.pdh", "input.txt"])
        .assert()
        .success();

    let reader = RandomAccessReader::new(File::open(&archive).unwrap()).unwrap();
    assert_eq!(reader.header().block_size, MAX_BLOCK_SIZE);
}

#[test]
fn create_rejects_an_out_of_range_block_size() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("input.txt"), b"hello").unwrap();
    let archive = dir.path().join("out.pdh");

    pdh_in(dir.path())
        .args(["create", "--block-size", "65MiB", "out.pdh", "input.txt"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("block size").and(predicate::str::contains("64 MiB")));

    assert!(!archive.exists());
}
