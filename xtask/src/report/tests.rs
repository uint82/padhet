use std::fs;

use super::*;
use crate::context::Context;
use crate::hardware::Hardware;

fn sample_context() -> Context {
    Context {
        command_line: "cargo xtask bench --corpus calgary".to_owned(),
        hardware: Hardware {
            cpu: Some("Example CPU".to_owned()),
            logical_cores: 8,
            memory_bytes: Some(16 * 1024 * 1024 * 1024),
            kernel: Some("6.1.0".to_owned()),
        },
    }
}

fn sample() -> Report {
    Report::new(
        Settings { runs: 3, warmup: 1 },
        sample_context(),
        vec![ToolReport {
            name: "pdh".to_owned(),
            version: "pdh 0.1.0 (format 0.1)".to_owned(),
            block_size: Some(8 * 1024 * 1024),
            history: History::ResetsPerBlock,
            compress: "pdh create".to_owned(),
            decompress: "pdh extract".to_owned(),
        }],
        vec![ResultRow {
            corpus: "calgary".to_owned(),
            file: "BOOK1".to_owned(),
            tool: "pdh".to_owned(),
            input_bytes: 768_771,
            compressed_bytes: 312_000,
            ratio: 2.46,
            compress_mbps: 400.0,
            decompress_mbps: 800.0,
        }],
    )
    .with_summaries(vec![SummaryRow {
        corpus: "calgary".to_owned(),
        tool: "pdh".to_owned(),
        files: 1,
        input_bytes: 768_771,
        compressed_bytes: 312_000,
        aggregate_ratio: 2.46,
        geometric_mean: 2.46,
        worst_file: "BOOK1".to_owned(),
        worst_ratio: 2.46,
    }])
}

#[test]
fn markdown_has_the_result_row() {
    assert!(sample().to_string().contains("| calgary | BOOK1 | pdh |"));
}

#[test]
fn markdown_has_the_tool_version() {
    assert!(sample().to_string().contains("pdh 0.1.0 (format 0.1)"));
}

#[test]
fn markdown_has_the_block_size_and_history() {
    let markdown = sample().to_string();
    assert!(markdown.contains("| 8.0 MiB | resets per block |"));
}

#[test]
fn missing_block_size_is_not_available() {
    assert_eq!(block_size_label(None), "n/a");
}

#[test]
fn history_is_serialized_as_a_snake_case_name() {
    let json = serde_json::to_value(sample()).expect("json");
    assert_eq!(json["tools"][0]["history"], "resets_per_block");
    assert_eq!(json["tools"][0]["block_size"], 8 * 1024 * 1024);
}

#[test]
fn markdown_has_the_corpus_summary() {
    let markdown = sample().to_string();
    assert!(markdown.contains("## Corpus summary"));
    assert!(markdown.contains("| calgary | pdh | 1 |"));
}

#[test]
fn markdown_without_summaries_has_no_summary_heading() {
    let report = Report::new(
        Settings { runs: 1, warmup: 0 },
        sample_context(),
        Vec::new(),
        Vec::new(),
    );
    assert!(!report.to_string().contains("## Corpus summary"));
}

#[test]
fn markdown_has_the_command_line() {
    assert!(
        sample()
            .to_string()
            .contains("Command: `cargo xtask bench --corpus calgary`")
    );
}

#[test]
fn markdown_has_the_hardware_summary() {
    assert!(
        sample()
            .to_string()
            .contains("Example CPU, 8 logical cores, 16.0 GiB, kernel 6.1.0")
    );
}

#[test]
fn json_has_the_run_context() {
    let json = serde_json::to_value(sample()).expect("json");
    assert_eq!(json["command_line"], "cargo xtask bench --corpus calgary");
    assert_eq!(json["hardware"]["logical_cores"], 8);
    assert_eq!(json["hardware"]["kernel"], "6.1.0");
}

#[test]
fn json_has_the_corpus_summary() {
    let json = serde_json::to_value(sample()).expect("json");
    assert_eq!(json["summaries"][0]["worst_file"], "BOOK1");
}

#[test]
fn json_has_top_level_runs() {
    let json = serde_json::to_value(sample()).expect("json");
    assert_eq!(json["runs"], 3);
    assert_eq!(json["warmup"], 1);
}

#[test]
fn json_has_the_schema_version() {
    let json = serde_json::to_value(sample()).expect("json");
    assert_eq!(json["schema"], 1);
}

#[test]
fn json_has_the_result_row() {
    let json = serde_json::to_value(sample()).expect("json");
    assert_eq!(json["results"][0]["file"], "BOOK1");
}

#[test]
fn write_json_ends_with_a_newline() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("report.json");
    sample().write_json(&path).expect("write");
    let text = fs::read_to_string(&path).expect("read");
    assert!(text.ends_with('\n'));
}
