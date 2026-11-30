use std::fs::File;
use std::io;
use std::path::Path;

use padhet_core::format::{EntryStats, RandomAccessReader};

use crate::bench::{self, BenchError, COMPRESSED_NAME};
use crate::context::Context;
use crate::manifest::{Corpus, Manifest};
use crate::pdh;
use crate::report::Settings;
use crate::tool::{Tool, pdh_tool};

mod report;
pub use report::Report;
use report::format_block_size;

const MIB: u32 = 1024 * 1024;
const BLOCK_SIZES: [u32; 3] = [8 * MIB, 32 * MIB, 64 * MIB];
const DEFAULT_CORPORA: [&str; 2] = ["silesia", "enwik8"];
const MEGABYTE: f64 = 1_000_000.0;

#[derive(Debug)]
pub struct Options {
    pub corpora: Vec<String>,
    pub runs: u32,
    pub warmup: u32,
}

struct Sample {
    file: String,
    input_bytes: u64,
    payload_bytes: u64,
    compress_mbps: f64,
    decompress_mbps: f64,
    peak_memory_bytes: Option<u64>,
    blocks: u32,
    boundaries: u32,
}

impl Sample {
    fn payload_ratio(&self) -> f64 {
        payload_ratio(self.input_bytes, self.payload_bytes)
    }
}

pub fn run(root: &Path, manifest: &Manifest, options: &Options) -> Result<Report, BenchError> {
    let names = selected_corpora(&options.corpora);
    let corpora = manifest.select(&names)?;
    let pdh = pdh::build(root)?;
    let settings = Settings {
        runs: options.runs,
        warmup: options.warmup,
    };
    let mut summaries = Vec::new();

    for corpus in corpora {
        let files = bench::corpus_files(root, corpus)?;
        for block_size in BLOCK_SIZES {
            let tool = pdh_tool(&pdh, block_size);
            let mut samples = Vec::with_capacity(files.len());
            for file in &files {
                let sample = sample(root, corpus, file, &tool, settings)?;
                eprintln!(
                    "{} {} {}: ratio {:.2}, {:.1} MB/s compress, {:.1} MB/s decompress",
                    corpus.name,
                    sample.file,
                    format_block_size(block_size),
                    sample.payload_ratio(),
                    sample.compress_mbps,
                    sample.decompress_mbps
                );
                samples.push(sample);
            }
            if let Some(summary) = summarize_group(&corpus.name, block_size, &samples) {
                summaries.push(summary);
            }
        }
    }

    Ok(Report::new(settings, Context::current(), summaries))
}

fn selected_corpora(requested: &[String]) -> Vec<String> {
    if requested.is_empty() {
        DEFAULT_CORPORA
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    } else {
        requested.to_vec()
    }
}

fn sample(
    root: &Path,
    corpus: &Corpus,
    file: &Path,
    tool: &Tool,
    settings: Settings,
) -> Result<Sample, BenchError> {
    let temp = tempfile::tempdir().map_err(|source| BenchError::Io {
        path: root.to_path_buf(),
        source,
    })?;
    let measurement = bench::measure(tool, file, temp.path(), settings)?;
    let stats = read_stats(&temp.path().join(COMPRESSED_NAME), file)?;
    if measurement.input_bytes > 0 && stats.stored_bytes == 0 {
        return Err(BenchError::EmptyPayload {
            tool: tool.name.to_owned(),
            file: file.display().to_string(),
        });
    }

    Ok(Sample {
        file: bench::relative_path(root, corpus, file),
        input_bytes: measurement.input_bytes,
        payload_bytes: stats.stored_bytes,
        compress_mbps: bench::throughput(measurement.input_bytes, measurement.compress),
        decompress_mbps: bench::throughput(measurement.input_bytes, measurement.decompress),
        peak_memory_bytes: measurement
            .compress_peak_memory_bytes
            .max(measurement.decompress_peak_memory_bytes),
        blocks: stats.blocks,
        boundaries: stats.blocks.saturating_sub(1),
    })
}

fn read_stats(archive: &Path, input: &Path) -> Result<EntryStats, BenchError> {
    let file = File::open(archive).map_err(|source| BenchError::Io {
        path: archive.to_path_buf(),
        source,
    })?;
    let mut reader = RandomAccessReader::new(file).map_err(|source| BenchError::Archive {
        path: archive.to_path_buf(),
        source,
    })?;
    let name = input.file_name().ok_or_else(|| BenchError::Io {
        path: input.to_path_buf(),
        source: io::Error::new(io::ErrorKind::InvalidInput, "input has no file name"),
    })?;
    let name = name.to_string_lossy();
    let index = reader
        .entry_index(&name)
        .ok_or_else(|| BenchError::MissingEntry {
            path: archive.to_path_buf(),
            entry: name.into_owned(),
        })?;
    reader
        .entry_stats(index)
        .map_err(|source| BenchError::Archive {
            path: archive.to_path_buf(),
            source,
        })
}

fn payload_ratio(input_bytes: u64, payload_bytes: u64) -> f64 {
    if input_bytes == 0 {
        1.0
    } else {
        input_bytes as f64 / payload_bytes as f64
    }
}

fn aggregate_speed(samples: &[Sample], compress: bool) -> f64 {
    let mut input_bytes = 0u64;
    let mut seconds = 0.0;
    for sample in samples {
        input_bytes += sample.input_bytes;
        let speed = if compress {
            sample.compress_mbps
        } else {
            sample.decompress_mbps
        };
        if speed > 0.0 {
            seconds += sample.input_bytes as f64 / (speed * MEGABYTE);
        }
    }

    if seconds > 0.0 {
        input_bytes as f64 / seconds / MEGABYTE
    } else {
        0.0
    }
}

fn summarize_group(corpus: &str, block_size: u32, samples: &[Sample]) -> Option<report::Summary> {
    let worst = samples.iter().min_by(|left, right| {
        left.payload_ratio()
            .total_cmp(&right.payload_ratio())
            .then_with(|| left.file.cmp(&right.file))
    })?;
    let input_bytes = samples.iter().map(|sample| sample.input_bytes).sum();
    let payload_bytes = samples.iter().map(|sample| sample.payload_bytes).sum();

    Some(report::Summary {
        corpus: corpus.to_owned(),
        block_size,
        files: samples.len(),
        input_bytes,
        payload_bytes,
        aggregate_ratio: payload_ratio(input_bytes, payload_bytes),
        worst_file: worst.file.clone(),
        worst_ratio: worst.payload_ratio(),
        compress_mbps: aggregate_speed(samples, true),
        decompress_mbps: aggregate_speed(samples, false),
        peak_memory_bytes: samples
            .iter()
            .filter_map(|sample| sample.peak_memory_bytes)
            .max(),
        blocks: samples.iter().map(|sample| u64::from(sample.blocks)).sum(),
        boundaries: samples
            .iter()
            .map(|sample| u64::from(sample.boundaries))
            .sum(),
    })
}

#[cfg(test)]
mod tests;
