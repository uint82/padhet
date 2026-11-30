mod bench;
mod cli;
mod context;
mod corpus;
mod download;
mod format;
mod gap;
mod hardware;
mod manifest;
mod pdh;
mod report;
mod sha256;
mod tool;
mod zip;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use format::format_bytes;
use manifest::Manifest;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(error.exit_code())
        }
    }
}

fn run() -> Result<(), AppError> {
    match cli::parse(std::env::args().skip(1))? {
        cli::Command::Help => {
            print!("{}", cli::USAGE);
            Ok(())
        }
        cli::Command::CorpusList => list_corpora(&workspace_root()),
        cli::Command::CorpusFetch { names } => fetch_corpora(&workspace_root(), &names),
        cli::Command::CorpusVerify { names } => verify_corpora(&workspace_root(), &names),
        cli::Command::Bench {
            corpora,
            tools,
            runs,
            warmup,
            json,
        } => run_bench(
            &workspace_root(),
            &bench::Options {
                corpora,
                tools,
                runs,
                warmup,
            },
            json.as_deref(),
        ),
        cli::Command::Gap {
            corpora,
            runs,
            warmup,
            json,
        } => run_gap(
            &workspace_root(),
            &gap::Options {
                corpora,
                runs,
                warmup,
            },
            json.as_deref(),
        ),
    }
}

fn run_bench(root: &Path, options: &bench::Options, json: Option<&Path>) -> Result<(), AppError> {
    let manifest = Manifest::load(&root.join(manifest::MANIFEST_PATH))?;
    let report = bench::run(root, &manifest, options)?;
    print!("{report}");
    if let Some(path) = json {
        report.write_json(path)?;
    }
    Ok(())
}

fn run_gap(root: &Path, options: &gap::Options, json: Option<&Path>) -> Result<(), AppError> {
    let manifest = Manifest::load(&root.join(manifest::MANIFEST_PATH))?;
    let report = gap::run(root, &manifest, options)?;
    print!("{report}");
    if let Some(path) = json {
        report.write_json(path)?;
    }
    Ok(())
}

fn fetch_corpora(root: &Path, names: &[String]) -> Result<(), AppError> {
    let manifest = Manifest::load(&root.join(manifest::MANIFEST_PATH))?;
    corpus::fetch(root, &manifest, names)?;
    Ok(())
}

fn verify_corpora(root: &Path, names: &[String]) -> Result<(), AppError> {
    let manifest = Manifest::load(&root.join(manifest::MANIFEST_PATH))?;
    corpus::verify(root, &manifest, names)?;
    Ok(())
}

fn list_corpora(root: &Path) -> Result<(), AppError> {
    let manifest = Manifest::load(&root.join(manifest::MANIFEST_PATH))?;
    let corpora = manifest.select(&[])?;
    let rows: Vec<(&str, String)> = corpora
        .iter()
        .map(|corpus| (corpus.name.as_str(), format_bytes(corpus.source_size())))
        .collect();
    let name_width = column_width(rows.iter().map(|(name, _)| name.len()), "NAME");
    let size_width = column_width(rows.iter().map(|(_, size)| size.len()), "SIZE");

    println!(
        "{:<name_width$} {:>size_width$}  DESCRIPTION",
        "NAME", "SIZE"
    );
    for (corpus, (name, size)) in corpora.iter().zip(rows) {
        println!(
            "{:<name_width$} {:>size_width$}  {}",
            name, size, corpus.description
        );
    }
    Ok(())
}

fn column_width(lengths: impl Iterator<Item = usize>, header: &str) -> usize {
    lengths.max().unwrap_or(0).max(header.len())
}

fn workspace_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir.parent().unwrap_or(manifest_dir).to_path_buf()
}

#[derive(Debug, thiserror::Error)]
enum AppError {
    #[error(transparent)]
    Usage(#[from] cli::UsageError),
    #[error(transparent)]
    Manifest(#[from] manifest::ManifestError),
    #[error(transparent)]
    Corpus(#[from] corpus::CorpusError),
    #[error(transparent)]
    Bench(#[from] bench::BenchError),
    #[error(transparent)]
    Report(#[from] report::ReportError),
}

impl AppError {
    fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => 2,
            Self::Manifest(_) | Self::Corpus(_) | Self::Bench(_) | Self::Report(_) => 1,
        }
    }
}
