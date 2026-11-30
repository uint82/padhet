use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;

use thiserror::Error;

use crate::manifest::ManifestError;
use crate::pdh::BuildError;
use crate::tool::ToolError;

#[derive(Debug, Clone, Copy)]
pub enum Phase {
    Compress,
    Decompress,
}

impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Compress => f.write_str("compress"),
            Self::Decompress => f.write_str("decompress"),
        }
    }
}

#[derive(Debug, Error)]
pub enum BenchError {
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    #[error(transparent)]
    Tool(#[from] ToolError),
    #[error(transparent)]
    Pdh(#[from] BuildError),
    #[error("corpus `{name}` is not downloaded; run `cargo xtask corpus fetch --corpus {name}`")]
    MissingCorpus { name: String },
    #[error("corpus `{name}` is missing `{path}`")]
    MissingFile { name: String, path: String },
    #[error("corpus `{name}` has no files")]
    EmptyCorpus { name: String },
    #[error("io {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("tool `{tool}` {phase} could not start: {source}")]
    Spawn {
        tool: String,
        phase: Phase,
        source: io::Error,
    },
    #[error("tool `{tool}` {phase} failed with {status}: {stderr}")]
    Failed {
        tool: String,
        phase: Phase,
        status: ExitStatus,
        stderr: String,
    },
    #[error("tool `{tool}` produced an empty archive for `{file}`")]
    EmptyArchive { tool: String, file: String },
    #[error("tool `{tool}` output for `{file}` does not match the input")]
    Mismatch { tool: String, file: String },
    #[error("benchmark has no timed runs")]
    NoRuns,
}
