use std::fs;
use std::time::Duration;

use super::*;
use crate::report::Settings;
use crate::tool::{Command, Input, Output};

fn test_tool(program: &'static str, args: &'static [&'static str]) -> Tool {
    Tool {
        name: "test",
        version: &[],
        compress: Command {
            program,
            args,
            input: Input::Stdin,
            output: Output::Stdout,
        },
        decompress: Command {
            program,
            args,
            input: Input::Stdin,
            output: Output::Stdout,
        },
    }
}

#[test]
fn ratio_of_empty_input_is_one() {
    assert_eq!(ratio(0, 0), 1.0);
}

#[test]
fn ratio_is_input_over_compressed() {
    assert_eq!(ratio(100, 25), 4.0);
}

#[test]
fn throughput_is_input_bytes_per_second() {
    assert_eq!(throughput(1_000_000, Duration::from_secs(1)), 1.0);
}

#[test]
fn zero_duration_throughput_is_finite() {
    assert!(throughput(1, Duration::ZERO).is_finite());
}

#[test]
fn update_best_keeps_the_fastest_runs() {
    let current = Measurement {
        input_bytes: 1,
        compressed_bytes: 1,
        compress: Duration::from_secs(2),
        decompress: Duration::from_secs(4),
    };
    let next = Measurement {
        input_bytes: 1,
        compressed_bytes: 1,
        compress: Duration::from_secs(1),
        decompress: Duration::from_secs(5),
    };
    let best = update_best(Some(current), next);
    assert_eq!(best.compress, Duration::from_secs(1));
    assert_eq!(best.decompress, Duration::from_secs(4));
}

#[test]
fn identical_files_are_equal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let left = dir.path().join("left");
    let right = dir.path().join("right");
    fs::write(&left, b"hello").expect("write");
    fs::write(&right, b"hello").expect("write");
    assert!(files_equal(&left, &right).expect("compare"));
}

#[test]
fn different_lengths_are_not_equal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let left = dir.path().join("left");
    let right = dir.path().join("right");
    fs::write(&left, b"hello").expect("write");
    fs::write(&right, b"hello!").expect("write");
    assert!(!files_equal(&left, &right).expect("compare"));
}

#[test]
fn different_contents_are_not_equal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let left = dir.path().join("left");
    let right = dir.path().join("right");
    fs::write(&left, b"hello").expect("write");
    fs::write(&right, b"world").expect("write");
    assert!(!files_equal(&left, &right).expect("compare"));
}

#[test]
fn walk_files_finds_nested_files_in_order() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir(dir.path().join("sub")).expect("dir");
    fs::write(dir.path().join("b"), b"b").expect("write");
    fs::write(dir.path().join("sub/a"), b"a").expect("write");
    let files = walk_files(dir.path()).expect("walk");
    assert_eq!(files, vec![dir.path().join("b"), dir.path().join("sub/a")]);
}

#[cfg(unix)]
#[test]
fn measure_accepts_a_passthrough_tool() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("input");
    fs::write(&input, b"hello").expect("write");
    let tool = test_tool("cat", &[]);
    let measurement =
        measure(&tool, &input, dir.path(), Settings { runs: 1, warmup: 0 }).expect("measure");
    assert_eq!(measurement.compressed_bytes, 5);
}

#[cfg(unix)]
#[test]
fn measure_rejects_a_failing_tool() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("input");
    fs::write(&input, b"hello").expect("write");
    let tool = test_tool("false", &[]);
    assert!(matches!(
        measure(&tool, &input, dir.path(), Settings { runs: 1, warmup: 0 },),
        Err(BenchError::Failed { .. })
    ));
}

#[cfg(unix)]
#[test]
fn measure_rejects_empty_output() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("input");
    fs::write(&input, b"hello").expect("write");
    let tool = test_tool("true", &[]);
    assert!(matches!(
        measure(&tool, &input, dir.path(), Settings { runs: 1, warmup: 0 },),
        Err(BenchError::EmptyArchive { .. })
    ));
}

#[cfg(unix)]
#[test]
fn measure_rejects_mismatched_output() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("input");
    fs::write(&input, b"hello").expect("write");
    let tool = test_tool("sh", &["-c", "printf bad"]);
    assert!(matches!(
        measure(&tool, &input, dir.path(), Settings { runs: 1, warmup: 0 },),
        Err(BenchError::Mismatch { .. })
    ));
}
