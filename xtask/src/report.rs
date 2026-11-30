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
        write_json_value(self, path)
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

pub(crate) fn write_json_value<T: Serialize>(value: &T, path: &Path) -> Result<(), ReportError> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    fs::write(path, text).map_err(|source| ReportError::Write {
        path: path.to_path_buf(),
        source,
    })
}

pub(crate) fn unix_time() -> u64 {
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
mod tests;
