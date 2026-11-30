use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use super::run::decompressed_path;
use super::*;
use crate::report::Settings;
use crate::tool::{Command, History, Input, Output};

fn test_tool(program: &'static str, args: &'static [&'static str]) -> Tool {
    Tool {
        name: "test",
        version: &[],
        compress: Command {
            program: program.into(),
            args,
            input: Input::Stdin,
            output: Output::Stdout,
        },
        decompress: Command {
            program: program.into(),
            args,
            input: Input::Stdin,
            output: Output::Stdout,
        },
        block_size: None,
        history: History::SingleStream,
    }
}

#[cfg(unix)]
fn test_directory_tool() -> Tool {
    Tool {
        name: "test-directory",
        version: &[],
        compress: Command {
            program: "cat".into(),
            args: &[],
            input: Input::Stdin,
            output: Output::Stdout,
        },
        decompress: Command {
            program: "sh".into(),
            args: &["-c", "cat \"$0\" > \"$1/input\"", "{in}", "{out}"],
            input: Input::File,
            output: Output::Directory,
        },
        block_size: None,
        history: History::SingleStream,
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
        compress_peak_memory_bytes: Some(10),
        decompress_peak_memory_bytes: Some(20),
    };
    let next = Measurement {
        input_bytes: 1,
        compressed_bytes: 1,
        compress: Duration::from_secs(1),
        decompress: Duration::from_secs(5),
        compress_peak_memory_bytes: Some(30),
        decompress_peak_memory_bytes: Some(15),
    };
    let best = update_best(Some(current), next);
    assert_eq!(best.compress, Duration::from_secs(1));
    assert_eq!(best.decompress, Duration::from_secs(4));
    assert_eq!(best.compress_peak_memory_bytes, Some(30));
    assert_eq!(best.decompress_peak_memory_bytes, Some(20));
}

#[test]
fn build_process_replaces_the_block_size_placeholder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("input");
    let output = dir.path().join("output");
    fs::write(&input, b"x").expect("write");
    let command = Command {
        program: "pdh".into(),
        args: &["--block-size", "{block_size}", "{in}", "{out}"],
        input: Input::File,
        output: Output::File,
    };
    let process = super::run::build_process(&command, &input, &output, Some(64 * 1024 * 1024))
        .expect("process");
    let args: Vec<String> = process
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    assert_eq!(args[0], "--block-size");
    assert_eq!(args[1], (64 * 1024 * 1024).to_string());
    assert_eq!(args[2], "input");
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
fn measure_accepts_a_directory_output() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("input");
    fs::write(&input, b"hello").expect("write");
    let tool = test_directory_tool();
    let measurement =
        measure(&tool, &input, dir.path(), Settings { runs: 1, warmup: 0 }).expect("measure");
    assert_eq!(measurement.compressed_bytes, 5);
    assert_eq!(
        fs::read(dir.path().join("decompressed/input")).expect("read"),
        b"hello"
    );
}

#[cfg(unix)]
#[test]
fn measure_replaces_a_previous_extraction_directory() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("input");
    fs::write(&input, b"hello").expect("write");
    let tool = test_directory_tool();
    let settings = Settings { runs: 1, warmup: 0 };
    measure(&tool, &input, dir.path(), settings).expect("first measure");
    fs::write(dir.path().join("decompressed/old"), b"stale").expect("write");
    measure(&tool, &input, dir.path(), settings).expect("second measure");
    assert!(!dir.path().join("decompressed/old").exists());
}

#[test]
fn directory_output_path_includes_the_input_name() {
    let command = Command {
        program: "pdh".into(),
        args: &[],
        input: Input::File,
        output: Output::Directory,
    };
    assert_eq!(
        decompressed_path(
            &command,
            &PathBuf::from("/tmp/input"),
            &PathBuf::from("/out")
        ),
        PathBuf::from("/out/input")
    );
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
