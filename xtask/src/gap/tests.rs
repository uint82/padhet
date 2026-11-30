use super::*;
use crate::context::Context;
use crate::hardware::Hardware;

fn sample(
    file: &str,
    input_bytes: u64,
    payload_bytes: u64,
    compress_mbps: f64,
    peak_memory_bytes: Option<u64>,
    blocks: u32,
) -> Sample {
    Sample {
        file: file.to_owned(),
        input_bytes,
        payload_bytes,
        compress_mbps,
        decompress_mbps: compress_mbps,
        peak_memory_bytes,
        blocks,
        boundaries: blocks.saturating_sub(1),
    }
}

fn summary() -> report::Summary {
    report::Summary {
        corpus: "silesia".to_owned(),
        block_size: 8 * MIB,
        files: 1,
        input_bytes: 100,
        payload_bytes: 50,
        aggregate_ratio: 2.0,
        worst_file: "dickens".to_owned(),
        worst_ratio: 2.0,
        compress_mbps: 10.0,
        decompress_mbps: 20.0,
        peak_memory_bytes: Some(1024),
        blocks: 3,
        boundaries: 2,
    }
}

fn context() -> Context {
    Context {
        command_line: "cargo xtask gap".to_owned(),
        hardware: Hardware {
            cpu: Some("Example CPU".to_owned()),
            logical_cores: 8,
            memory_bytes: Some(16 * 1024 * 1024 * 1024),
            kernel: Some("6.1.0".to_owned()),
        },
    }
}

#[test]
fn payload_ratio_of_empty_input_is_one() {
    assert_eq!(payload_ratio(0, 0), 1.0);
}

#[test]
fn payload_ratio_is_input_over_payload() {
    assert_eq!(payload_ratio(100, 25), 4.0);
}

#[test]
fn aggregate_speed_weights_by_input_bytes() {
    let samples = vec![
        sample("a", 1_000_000, 1, 1.0, None, 1),
        sample("b", 1_000_000, 1, 2.0, None, 1),
    ];
    assert!((aggregate_speed(&samples, true) - 4.0 / 3.0).abs() < 1e-9);
}

#[test]
fn summary_uses_payload_ratio_and_worst_file() {
    let samples = vec![
        sample("a", 100, 50, 1.0, None, 1),
        sample("b", 100, 100, 1.0, None, 1),
    ];
    let summary = summarize_group("silesia", 8 * MIB, &samples).expect("summary");

    assert_eq!(summary.files, 2);
    assert_eq!(summary.payload_bytes, 150);
    assert!((summary.aggregate_ratio - 200.0 / 150.0).abs() < 1e-9);
    assert_eq!(summary.worst_file, "b");
    assert_eq!(summary.worst_ratio, 1.0);
}

#[test]
fn summary_sums_blocks_and_boundaries() {
    let samples = vec![
        sample("a", 10, 5, 1.0, None, 3),
        sample("b", 10, 5, 1.0, None, 1),
    ];
    let summary = summarize_group("silesia", 8 * MIB, &samples).expect("summary");

    assert_eq!(summary.blocks, 4);
    assert_eq!(summary.boundaries, 2);
}

#[test]
fn summary_takes_the_maximum_peak_memory() {
    let samples = vec![
        sample("a", 10, 5, 1.0, Some(10), 1),
        sample("b", 10, 5, 1.0, None, 1),
        sample("c", 10, 5, 1.0, Some(20), 1),
    ];
    let summary = summarize_group("silesia", 8 * MIB, &samples).expect("summary");

    assert_eq!(summary.peak_memory_bytes, Some(20));
}

#[test]
fn summary_of_no_samples_is_none() {
    assert!(summarize_group("silesia", 8 * MIB, &[]).is_none());
}

#[test]
fn selected_corpora_defaults_to_the_gap_targets() {
    assert_eq!(
        selected_corpora(&[]),
        vec!["silesia".to_owned(), "enwik8".to_owned()]
    );
}

#[test]
fn selected_corpora_honors_an_explicit_list() {
    assert_eq!(
        selected_corpora(&["calgary".to_owned()]),
        vec!["calgary".to_owned()]
    );
}

#[test]
fn markdown_names_payload_bytes_and_boundaries() {
    let report = Report::new(Settings { runs: 1, warmup: 0 }, context(), vec![summary()]);
    let markdown = report.to_string();

    assert!(markdown.contains("Payload bytes exclude block headers"));
    assert!(markdown.contains("| silesia | 8.0 MiB | 1 |"));
    assert!(markdown.contains("| 2 |"));
}

#[test]
fn json_has_the_schema_and_payload_summary() {
    let report = Report::new(Settings { runs: 1, warmup: 0 }, context(), vec![summary()]);
    let json = serde_json::to_value(report).expect("json");

    assert_eq!(json["schema"], 1);
    assert_eq!(json["summaries"][0]["payload_bytes"], 50);
    assert_eq!(json["summaries"][0]["boundaries"], 2);
}
