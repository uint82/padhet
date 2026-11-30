use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use thiserror::Error;

use crate::context::Context;
use crate::format::format_bytes;
use crate::tool::{History, Tool};

mod summary;
pub use summary::SummaryRow;

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Settings {
    pub runs: u32,
    pub warmup: u32,
}

#[derive(Debug, Serialize)]
pub struct ToolReport {
    pub name: String,
    pub version: String,
    pub block_size: Option<u32>,
    pub history: History,
    pub compress: String,
    pub decompress: String,
}

#[derive(Debug, Serialize)]
pub struct ResultRow {
    pub corpus: String,
    pub file: String,
    pub tool: String,
    pub input_bytes: u64,
    pub compressed_bytes: u64,
    pub ratio: f64,
    pub compress_mbps: f64,
    pub decompress_mbps: f64,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: u32,
    pub generated_at_unix: u64,
    pub os: &'static str,
    pub arch: &'static str,
    #[serde(flatten)]
    pub context: Context,
    #[serde(flatten)]
    pub settings: Settings,
    pub tools: Vec<ToolReport>,
    pub results: Vec<ResultRow>,
    pub summaries: Vec<SummaryRow>,
}

impl ToolReport {
    pub fn from_tool(tool: &Tool, version: String) -> Self {
        Self {
            name: tool.name.to_owned(),
            version,
            block_size: tool.block_size,
            history: tool.history,
            compress: tool.compress.display(),
            decompress: tool.decompress.display(),
        }
    }
}

impl Report {
    pub fn new(
        settings: Settings,
        context: Context,
        tools: Vec<ToolReport>,
        results: Vec<ResultRow>,
    ) -> Self {
        Self {
            schema: SCHEMA_VERSION,
            generated_at_unix: unix_time(),
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            context,
            settings,
            tools,
            results,
            summaries: Vec::new(),
        }
    }

    pub fn with_summaries(mut self, summaries: Vec<SummaryRow>) -> Self {
        self.summaries = summaries;
        self
    }

    pub fn write_json(&self, path: &Path) -> Result<(), ReportError> {
        let mut text = serde_json::to_string_pretty(self)?;
        text.push('\n');
        fs::write(path, text).map_err(|source| ReportError::Write {
            path: path.to_path_buf(),
            source,
        })
    }

    fn write_header(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "# Padhet benchmark report")?;
        writeln!(f)?;
        writeln!(
            f,
            "Generated at Unix time {} on {}/{}.",
            self.generated_at_unix, self.os, self.arch
        )?;
        writeln!(f, "Command: `{}`", self.context.command_line)?;
        writeln!(f, "Hardware: {}.", self.context.hardware.summary())?;
        writeln!(
            f,
            "Runs: {}, warmup: {}.",
            self.settings.runs, self.settings.warmup
        )?;
        writeln!(f)
    }

    fn write_results(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "| Corpus | File | Tool | Input | Compressed | Ratio | Compress | Decompress |"
        )?;
        writeln!(f, "| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |")?;
        for row in &self.results {
            writeln!(
                f,
                "| {} | {} | {} | {} | {} | {:.2} | {:.1} MB/s | {:.1} MB/s |",
                row.corpus,
                row.file,
                row.tool,
                format_bytes(row.input_bytes),
                format_bytes(row.compressed_bytes),
                row.ratio,
                row.compress_mbps,
                row.decompress_mbps
            )?;
        }
        writeln!(f)
    }

    fn write_tools(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "## Tools")?;
        writeln!(f)?;
        writeln!(
            f,
            "| Tool | Version | Block size | History | Compress | Decompress |"
        )?;
        writeln!(f, "| --- | --- | ---: | --- | --- | --- |")?;
        for tool in &self.tools {
            writeln!(
                f,
                "| {} | {} | {} | {} | `{}` | `{}` |",
                tool.name,
                tool.version,
                block_size_label(tool.block_size),
                tool.history.label(),
                tool.compress,
                tool.decompress
            )?;
        }
        Ok(())
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_header(f)?;
        self.write_results(f)?;
        summary::write(&self.summaries, f)?;
        self.write_tools(f)
    }
}

fn block_size_label(block_size: Option<u32>) -> String {
    block_size
        .map(|bytes| format_bytes(u64::from(bytes)))
        .unwrap_or_else(|| "n/a".to_owned())
}

fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("serialize report: {0}")]
    Json(#[from] serde_json::Error),
    #[error("write {path}: {source}")]
    Write { path: PathBuf, source: io::Error },
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
