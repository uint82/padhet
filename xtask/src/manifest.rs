use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use thiserror::Error;

use crate::sha256::Sha256;

pub const MANIFEST_PATH: &str = "bench/corpus.toml";

const MANIFEST_VERSION: u32 = 1;
const MAX_SOURCE_BYTES: u64 = 8 * 1024 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub version: u32,
    #[serde(rename = "corpus", default)]
    pub corpora: Vec<Corpus>,
}

#[derive(Debug, Deserialize)]
pub struct Corpus {
    pub name: String,
    pub description: String,
    pub license: String,
    #[serde(default)]
    pub archive: Option<Archive>,
    #[serde(default)]
    pub files: Vec<File>,
}

#[derive(Debug, Deserialize)]
pub struct Archive {
    pub url: String,
    // TODO: remove the allow once fetch verifies this hash.
    #[allow(dead_code)]
    pub sha256: Sha256,
    pub size: u64,
}

#[derive(Debug, Deserialize)]
pub struct File {
    pub path: String,
    pub url: String,
    // TODO: remove the allow once fetch verifies this hash.
    #[allow(dead_code)]
    pub sha256: Sha256,
    pub size: u64,
}

impl Manifest {
    pub fn load(path: &Path) -> Result<Self, ManifestError> {
        let text = fs::read_to_string(path).map_err(|source| ManifestError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&text, path)
    }

    pub fn parse(text: &str, path: &Path) -> Result<Self, ManifestError> {
        let manifest: Self = toml::from_str(text).map_err(|source| ManifestError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    fn validate(&self) -> Result<(), ManifestError> {
        if self.version != MANIFEST_VERSION {
            return Err(ManifestError::Version(self.version));
        }
        if self.corpora.is_empty() {
            return Err(ManifestError::NoCorpora);
        }

        let mut names = HashSet::new();
        for corpus in &self.corpora {
            if !names.insert(corpus.name.as_str()) {
                return Err(ManifestError::DuplicateCorpus(corpus.name.clone()));
            }
            corpus.validate()?;
        }
        Ok(())
    }

    pub fn select<'a>(&'a self, names: &[String]) -> Result<Vec<&'a Corpus>, ManifestError> {
        if names.is_empty() {
            return Ok(self.corpora.iter().collect());
        }

        for name in names {
            if !self.corpora.iter().any(|corpus| corpus.name == *name) {
                return Err(ManifestError::UnknownCorpus(name.clone()));
            }
        }
        Ok(self
            .corpora
            .iter()
            .filter(|corpus| names.contains(&corpus.name))
            .collect())
    }
}

impl Corpus {
    pub fn source_size(&self) -> u64 {
        match &self.archive {
            Some(archive) => archive.size,
            None => self
                .files
                .iter()
                .fold(0, |total, file| total.saturating_add(file.size)),
        }
    }

    fn validate(&self) -> Result<(), ManifestError> {
        validate_name(&self.name)?;
        validate_field(&self.name, "description", &self.description)?;
        validate_field(&self.name, "license", &self.license)?;

        match (&self.archive, self.files.is_empty()) {
            (Some(archive), true) => validate_archive(&self.name, archive),
            (None, false) => validate_files(&self.name, &self.files),
            _ => Err(ManifestError::InvalidSource(self.name.clone())),
        }
    }
}

fn validate_name(name: &str) -> Result<(), ManifestError> {
    let is_valid = !name.is_empty()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-');

    if is_valid {
        Ok(())
    } else {
        Err(ManifestError::InvalidName(name.to_owned()))
    }
}

fn validate_field(corpus: &str, field: &'static str, value: &str) -> Result<(), ManifestError> {
    if value.trim().is_empty() {
        Err(ManifestError::EmptyField {
            corpus: corpus.to_owned(),
            field,
        })
    } else {
        Ok(())
    }
}

fn validate_archive(corpus: &str, archive: &Archive) -> Result<(), ManifestError> {
    validate_url(corpus, &archive.url)?;
    validate_size(corpus, archive.size)
}

fn validate_files(corpus: &str, files: &[File]) -> Result<(), ManifestError> {
    let mut paths = HashSet::new();
    for file in files {
        validate_url(corpus, &file.url)?;
        validate_size(corpus, file.size)?;
        validate_relative_path(&file.path).map_err(|_| ManifestError::InvalidPath {
            corpus: corpus.to_owned(),
            path: file.path.clone(),
        })?;
        if !paths.insert(file.path.as_str()) {
            return Err(ManifestError::DuplicateFile {
                corpus: corpus.to_owned(),
                path: file.path.clone(),
            });
        }
    }
    Ok(())
}

fn validate_url(corpus: &str, url: &str) -> Result<(), ManifestError> {
    if url.starts_with("https://") && url.len() > "https://".len() {
        Ok(())
    } else {
        Err(ManifestError::InvalidUrl {
            corpus: corpus.to_owned(),
            url: url.to_owned(),
        })
    }
}

fn validate_size(corpus: &str, size: u64) -> Result<(), ManifestError> {
    if size > 0 && size <= MAX_SOURCE_BYTES {
        Ok(())
    } else {
        Err(ManifestError::InvalidSize {
            corpus: corpus.to_owned(),
            size,
        })
    }
}

pub fn validate_relative_path(path: &str) -> Result<(), &'static str> {
    if path.is_empty() {
        return Err("path is empty");
    }
    if path.contains('\\') {
        return Err("path contains a backslash");
    }
    if path.starts_with('/') {
        return Err("path is absolute");
    }

    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err("path has an empty or relative component");
        }
        if part.contains(':') || part.contains('\0') {
            return Err("path has a drive, stream, or NUL prefix");
        }
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum ManifestError {
    #[error("read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("parse {path}: {source}")]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
    #[error("unsupported manifest version {0}")]
    Version(u32),
    #[error("manifest has no corpora")]
    NoCorpora,
    #[error("corpus name `{0}` is invalid; use lowercase letters, digits, and hyphens")]
    InvalidName(String),
    #[error("duplicate corpus `{0}`")]
    DuplicateCorpus(String),
    #[error("corpus `{corpus}` has an empty {field}")]
    EmptyField { corpus: String, field: &'static str },
    #[error("corpus `{0}` must have exactly one of `archive` or `files`")]
    InvalidSource(String),
    #[error("corpus `{corpus}` has an invalid url `{url}`; use https")]
    InvalidUrl { corpus: String, url: String },
    #[error("corpus `{corpus}` has an invalid size {size}")]
    InvalidSize { corpus: String, size: u64 },
    #[error("corpus `{corpus}` has an invalid path `{path}`")]
    InvalidPath { corpus: String, path: String },
    #[error("corpus `{corpus}` lists `{path}` twice")]
    DuplicateFile { corpus: String, path: String },
    #[error("unknown corpus `{0}`")]
    UnknownCorpus(String),
}

#[cfg(test)]
mod tests;
