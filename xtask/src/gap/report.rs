use std::fmt;
use std::path::Path;

use serde::Serialize;

use crate::context::Context;
use crate::format::format_bytes;
use crate::report::{self, ReportError, Settings};

use super::BLOCK_SIZES;

const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Serialize)]
pub struct Summary {
    pub corpus: String,
    pub block_size: u32,
    pub files: usize,
    pub input_bytes: u64,
    pub payload_bytes: u64,
    pub aggregate_ratio: f64,
    pub worst_file: String,
    pub worst_ratio: f64,
    pub compress_mbps: f64,
    pub decompress_mbps: f64,
    pub peak_memory_bytes: Option<u64>,
    pub blocks: u64,
    pub boundaries: u64,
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
    pub block_sizes: Vec<u32>,
    pub summaries: Vec<Summary>,
}

impl Report {
    pub(super) fn new(settings: Settings, context: Context, summaries: Vec<Summary>) -> Self {
        Self {
            schema: SCHEMA_VERSION,
            generated_at_unix: report::unix_time(),
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            context,
            settings,
            block_sizes: BLOCK_SIZES.to_vec(),
            summaries,
        }
    }

    pub fn write_json(&self, path: &Path) -> Result<(), ReportError> {
        report::write_json_value(self, path)
    }

    fn write_header(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sizes = self
            .block_sizes
            .iter()
            .map(|&size| format_block_size(size))
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(f, "# Padhet whole-file gap report")?;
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
        writeln!(f, "Block sizes: {sizes}.")?;
        writeln!(
            f,
            "Payload bytes exclude block headers; boundaries are blocks minus one per file."
        )?;
        writeln!(f)
    }

    fn write_summaries(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "| Corpus | Block size | Files | Input | Payload | Payload ratio | Worst file | Worst ratio | Compress | Decompress | Peak memory | Blocks | Boundaries |"
        )?;
        writeln!(
            f,
            "| --- | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |"
        )?;
        for summary in &self.summaries {
            writeln!(
                f,
                "| {} | {} | {} | {} | {} | {:.2} | {} | {:.2} | {:.1} MB/s | {:.1} MB/s | {} | {} | {} |",
                summary.corpus,
                format_block_size(summary.block_size),
                summary.files,
                format_bytes(summary.input_bytes),
                format_bytes(summary.payload_bytes),
                summary.aggregate_ratio,
                summary.worst_file,
                summary.worst_ratio,
                summary.compress_mbps,
                summary.decompress_mbps,
                format_peak(summary.peak_memory_bytes),
                summary.blocks,
                summary.boundaries
            )?;
        }
        Ok(())
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_header(f)?;
        self.write_summaries(f)
    }
}

pub(super) fn format_block_size(block_size: u32) -> String {
    format_bytes(u64::from(block_size))
}

fn format_peak(bytes: Option<u64>) -> String {
    bytes.map(format_bytes).unwrap_or_else(|| "n/a".to_owned())
}
