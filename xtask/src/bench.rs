use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::context::Context;
use crate::corpus::CORPUS_DIR;
use crate::manifest::{Corpus, Manifest};
use crate::pdh;
use crate::report::{Report, ResultRow, Settings, ToolReport};
use crate::tool::{self, Tool};

mod error;
mod run;
mod summary;
mod usage;

pub use error::BenchError;
use run::Run;

pub(crate) const COMPRESSED_NAME: &str = "compressed.7z";
const COMPARE_BUFFER: usize = 64 * 1024;
const MEGABYTE: f64 = 1_000_000.0;
const MIN_ELAPSED: Duration = Duration::from_nanos(1);

#[derive(Debug)]
pub struct Options {
    pub corpora: Vec<String>,
    pub tools: Vec<String>,
    pub runs: u32,
    pub warmup: u32,
}

pub fn run(root: &Path, manifest: &Manifest, options: &Options) -> Result<Report, BenchError> {
    let corpora = manifest.select(&options.corpora)?;
    let pdh = if pdh::wants(&options.tools) {
        pdh::build(root)?
    } else {
        pdh::binary(root)
    };
    let selected = tool::select(&options.tools, &pdh)?;
    let settings = Settings {
        runs: options.runs,
        warmup: options.warmup,
    };
    let context = Context::current();
    let benchmark = Benchmark { root, settings };
    let mut results = Vec::new();

    for corpus in corpora {
        for file in corpus_files(root, corpus)? {
            for (tool, _) in &selected {
                let row = benchmark.file(corpus, &file, tool)?;
                eprintln!(
                    "{} {} {}: ratio {:.2}, {:.1} MB/s compress, {:.1} MB/s decompress",
                    row.corpus,
                    row.file,
                    row.tool,
                    row.ratio,
                    row.compress_mbps,
                    row.decompress_mbps
                );
                results.push(row);
            }
        }
    }

    let tools = selected
        .into_iter()
        .map(|(tool, version)| ToolReport::from_tool(&tool, version))
        .collect();
    let summaries = summary::summarize(&results);
    Ok(Report::new(settings, context, tools, results).with_summaries(summaries))
}

struct Benchmark<'a> {
    root: &'a Path,
    settings: Settings,
}

impl Benchmark<'_> {
    fn file(&self, corpus: &Corpus, file: &Path, tool: &Tool) -> Result<ResultRow, BenchError> {
        let temp = tempfile::tempdir().map_err(|source| BenchError::Io {
            path: self.root.to_path_buf(),
            source,
        })?;
        let measurement = measure(tool, file, temp.path(), self.settings)?;

        Ok(ResultRow {
            corpus: corpus.name.clone(),
            file: relative_path(self.root, corpus, file),
            tool: tool.name.to_owned(),
            input_bytes: measurement.input_bytes,
            compressed_bytes: measurement.compressed_bytes,
            ratio: ratio(measurement.input_bytes, measurement.compressed_bytes),
            compress_mbps: throughput(measurement.input_bytes, measurement.compress),
            decompress_mbps: throughput(measurement.input_bytes, measurement.decompress),
        })
    }
}

pub(crate) fn relative_path(root: &Path, corpus: &Corpus, file: &Path) -> String {
    file.strip_prefix(root.join(CORPUS_DIR).join(&corpus.name))
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

pub(crate) fn corpus_files(root: &Path, corpus: &Corpus) -> Result<Vec<PathBuf>, BenchError> {
    let dir = root.join(CORPUS_DIR).join(&corpus.name);
    if !dir.is_dir() {
        return Err(BenchError::MissingCorpus {
            name: corpus.name.clone(),
        });
    }

    let mut files = if corpus.archive.is_some() {
        walk_files(&dir).map_err(|source| BenchError::Io {
            path: dir.clone(),
            source,
        })?
    } else {
        let mut files = Vec::with_capacity(corpus.files.len());
        for file in &corpus.files {
            let path = dir.join(&file.path);
            if !path.is_file() {
                return Err(BenchError::MissingFile {
                    name: corpus.name.clone(),
                    path: file.path.clone(),
                });
            }
            files.push(path);
        }
        files
    };

    files.sort();
    if files.is_empty() {
        return Err(BenchError::EmptyCorpus {
            name: corpus.name.clone(),
        });
    }
    Ok(files)
}

fn walk_files(dir: &Path) -> Result<Vec<PathBuf>, io::Error> {
    let mut files = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in fs::read_dir(&current)? {
            let entry = entry?;
            let path = entry.path();
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                pending.push(path);
            } else if file_type.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

pub(crate) fn measure(
    tool: &Tool,
    input: &Path,
    temp: &Path,
    settings: Settings,
) -> Result<Measurement, BenchError> {
    let input_bytes = fs::metadata(input)
        .map_err(|source| BenchError::Io {
            path: input.to_path_buf(),
            source,
        })?
        .len();
    let run = Run {
        tool,
        input,
        input_bytes,
        temp,
    };
    let mut best = None;
    let total = u64::from(settings.warmup) + u64::from(settings.runs);

    for index in 0..total {
        let measurement = run.once()?;
        if index >= u64::from(settings.warmup) {
            best = Some(update_best(best, measurement));
        }
    }

    best.ok_or(BenchError::NoRuns)
}

fn verify(tool: &Tool, input: &Path, decompressed: &Path) -> Result<(), BenchError> {
    let equal = files_equal(input, decompressed).map_err(|source| BenchError::Io {
        path: decompressed.to_path_buf(),
        source,
    })?;
    if equal {
        Ok(())
    } else {
        Err(BenchError::Mismatch {
            tool: tool.name.to_owned(),
            file: input.display().to_string(),
        })
    }
}

fn files_equal(left: &Path, right: &Path) -> Result<bool, io::Error> {
    let left_len = fs::metadata(left)?.len();
    let right_len = fs::metadata(right)?.len();
    if left_len != right_len {
        return Ok(false);
    }

    let mut left = BufReader::new(File::open(left)?);
    let mut right = BufReader::new(File::open(right)?);
    let mut left_buffer = [0; COMPARE_BUFFER];
    let mut right_buffer = [0; COMPARE_BUFFER];
    loop {
        let left_read = left.read(&mut left_buffer)?;
        let right_read = right.read(&mut right_buffer)?;
        if left_read != right_read {
            return Ok(false);
        }
        if left_read == 0 {
            return Ok(true);
        }
        if left_buffer[..left_read] != right_buffer[..right_read] {
            return Ok(false);
        }
    }
}

fn update_best(current: Option<Measurement>, next: Measurement) -> Measurement {
    match current {
        Some(current) => Measurement {
            input_bytes: next.input_bytes,
            compressed_bytes: next.compressed_bytes,
            compress: current.compress.min(next.compress),
            decompress: current.decompress.min(next.decompress),
            compress_peak_memory_bytes: current
                .compress_peak_memory_bytes
                .max(next.compress_peak_memory_bytes),
            decompress_peak_memory_bytes: current
                .decompress_peak_memory_bytes
                .max(next.decompress_peak_memory_bytes),
        },
        None => next,
    }
}

fn remove_if_exists(path: &Path) -> Result<(), BenchError> {
    let result = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(source) => {
            return Err(BenchError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    result.map_err(|source| BenchError::Io {
        path: path.to_path_buf(),
        source,
    })
}

pub(crate) fn ratio(input_bytes: u64, compressed_bytes: u64) -> f64 {
    if input_bytes == 0 {
        1.0
    } else {
        input_bytes as f64 / compressed_bytes as f64
    }
}

pub(crate) fn throughput(input_bytes: u64, duration: Duration) -> f64 {
    let seconds = duration.max(MIN_ELAPSED).as_secs_f64();
    input_bytes as f64 / seconds / MEGABYTE
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Measurement {
    pub(crate) input_bytes: u64,
    pub(crate) compressed_bytes: u64,
    pub(crate) compress: Duration,
    pub(crate) decompress: Duration,
    pub(crate) compress_peak_memory_bytes: Option<u64>,
    pub(crate) decompress_peak_memory_bytes: Option<u64>,
}

#[cfg(test)]
mod tests;
