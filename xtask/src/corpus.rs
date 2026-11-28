use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::download::{self, DownloadError, Source};
use crate::manifest::{Archive, Corpus, Manifest, ManifestError};
use crate::sha256::{Sha256, Sha256Writer};
use crate::zip::{self, ExtractError};

pub const CORPUS_DIR: &str = "bench/corpus";
const CACHE_DIR: &str = ".cache";
const STATE_DIR: &str = ".state";
const TEMP_DIR: &str = ".tmp";

pub fn fetch(root: &Path, manifest: &Manifest, names: &[String]) -> Result<(), CorpusError> {
    for corpus in manifest.select(names)? {
        match &corpus.archive {
            Some(archive) => fetch_archive(root, corpus, archive)?,
            None => fetch_files(root, corpus)?,
        }
    }
    Ok(())
}

pub fn verify(root: &Path, manifest: &Manifest, names: &[String]) -> Result<(), CorpusError> {
    let mut failures = 0;
    for corpus in manifest.select(names)? {
        match verify_corpus(root, corpus) {
            Ok(()) => eprintln!("{}: ok", corpus.name),
            Err(error) => {
                eprintln!("{}: {error}", corpus.name);
                failures += 1;
            }
        }
    }

    if failures == 0 {
        Ok(())
    } else {
        Err(CorpusError::VerificationFailed { failures })
    }
}

fn fetch_archive(root: &Path, corpus: &Corpus, archive: &Archive) -> Result<(), CorpusError> {
    let paths = Paths::new(root, &corpus.name);
    if archive_is_current(&paths, archive.sha256)? {
        eprintln!("{}: up to date", corpus.name);
        return Ok(());
    }

    download_archive(archive, &paths.cache, &corpus.name)?;
    extract_archive(archive, &paths)?;
    eprintln!("{}: fetched", corpus.name);
    Ok(())
}

fn archive_is_current(paths: &Paths, expected: Sha256) -> Result<bool, CorpusError> {
    if !paths.dir.is_dir() || !paths.cache.is_file() {
        return Ok(false);
    }

    let marker = match fs::read_to_string(&paths.state) {
        Ok(marker) => marker,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(source) => {
            return Err(CorpusError::Io {
                path: paths.state.clone(),
                source,
            });
        }
    };
    if marker.trim() != expected.to_hex() {
        return Ok(false);
    }
    Ok(hash_file(&paths.cache)? == expected)
}

fn download_archive(archive: &Archive, cache: &Path, name: &str) -> Result<(), CorpusError> {
    if cache.is_file() && hash_file(cache)? == archive.sha256 {
        return Ok(());
    }

    let source = Source {
        url: &archive.url,
        sha256: archive.sha256,
        size: archive.size,
    };
    download_file(&source, cache, name)
}

fn extract_archive(archive: &Archive, paths: &Paths) -> Result<(), CorpusError> {
    if paths.temp.exists() {
        fs::remove_dir_all(&paths.temp).map_err(|source| CorpusError::Io {
            path: paths.temp.clone(),
            source,
        })?;
    }
    fs::create_dir_all(&paths.temp).map_err(|source| CorpusError::Io {
        path: paths.temp.clone(),
        source,
    })?;

    let file = File::open(&paths.cache).map_err(|source| CorpusError::Io {
        path: paths.cache.clone(),
        source,
    })?;
    zip::extract_zip(BufReader::new(file), &paths.temp)?;

    if paths.dir.exists() {
        fs::remove_dir_all(&paths.dir).map_err(|source| CorpusError::Io {
            path: paths.dir.clone(),
            source,
        })?;
    }
    fs::rename(&paths.temp, &paths.dir).map_err(|source| CorpusError::Io {
        path: paths.dir.clone(),
        source,
    })?;
    write_state(&paths.state, archive.sha256)
}

fn write_state(path: &Path, sha256: Sha256) -> Result<(), CorpusError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| CorpusError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(path, format!("{}\n", sha256.to_hex())).map_err(|source| CorpusError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn fetch_files(root: &Path, corpus: &Corpus) -> Result<(), CorpusError> {
    let paths = Paths::new(root, &corpus.name);
    let mut fetched = false;
    for file in &corpus.files {
        let dest = paths.dir.join(&file.path);
        if dest.is_file() && hash_file(&dest)? == file.sha256 {
            continue;
        }

        let source = Source {
            url: &file.url,
            sha256: file.sha256,
            size: file.size,
        };
        download_file(&source, &dest, &corpus.name)?;
        fetched = true;
    }

    if fetched {
        eprintln!("{}: fetched", corpus.name);
    } else {
        eprintln!("{}: up to date", corpus.name);
    }
    Ok(())
}

fn download_file(source: &Source<'_>, dest: &Path, name: &str) -> Result<(), CorpusError> {
    download::fetch(source, dest).map_err(|source| CorpusError::Download {
        name: name.to_owned(),
        source,
    })
}

fn verify_corpus(root: &Path, corpus: &Corpus) -> Result<(), CorpusError> {
    match &corpus.archive {
        Some(archive) => verify_archive(root, corpus, archive),
        None => verify_files(root, corpus),
    }
}

fn verify_archive(root: &Path, corpus: &Corpus, archive: &Archive) -> Result<(), CorpusError> {
    let paths = Paths::new(root, &corpus.name);
    verify_file(&paths.cache, archive.sha256)?;
    if !paths.dir.is_dir() {
        return Err(CorpusError::Missing { path: paths.dir });
    }

    let marker = fs::read_to_string(&paths.state).map_err(|source| CorpusError::Io {
        path: paths.state.clone(),
        source,
    })?;
    if marker.trim() != archive.sha256.to_hex() {
        return Err(CorpusError::State { path: paths.state });
    }
    Ok(())
}

fn verify_files(root: &Path, corpus: &Corpus) -> Result<(), CorpusError> {
    let paths = Paths::new(root, &corpus.name);
    if !paths.dir.is_dir() {
        return Err(CorpusError::Missing { path: paths.dir });
    }

    for file in &corpus.files {
        verify_file(&paths.dir.join(&file.path), file.sha256)?;
    }
    Ok(())
}

fn verify_file(path: &Path, expected: Sha256) -> Result<(), CorpusError> {
    let actual = hash_file(path)?;
    if actual != expected {
        return Err(CorpusError::Checksum {
            path: path.to_path_buf(),
            expected,
            actual,
        });
    }
    Ok(())
}

fn hash_file(path: &Path) -> Result<Sha256, CorpusError> {
    let mut file = File::open(path).map_err(|source| CorpusError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut sink = Sha256Writer::new(io::sink());
    io::copy(&mut file, &mut sink).map_err(|source| CorpusError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(sink.finish())
}

struct Paths {
    dir: PathBuf,
    cache: PathBuf,
    state: PathBuf,
    temp: PathBuf,
}

impl Paths {
    fn new(root: &Path, name: &str) -> Self {
        let base = root.join(CORPUS_DIR);
        Self {
            dir: base.join(name),
            cache: base.join(CACHE_DIR).join(format!("{name}.zip")),
            state: base.join(STATE_DIR).join(name),
            temp: base.join(TEMP_DIR).join(name),
        }
    }
}

#[derive(Debug, Error)]
pub enum CorpusError {
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    #[error(transparent)]
    Extract(#[from] ExtractError),
    #[error("download {name}: {source}")]
    Download { name: String, source: DownloadError },
    #[error("io {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("missing `{path}`")]
    Missing { path: PathBuf },
    #[error("checksum mismatch for `{path}`: expected {expected}, got {actual}")]
    Checksum {
        path: PathBuf,
        expected: Sha256,
        actual: Sha256,
    },
    #[error("state marker `{path}` does not match the manifest")]
    State { path: PathBuf },
    #[error("{failures} corpus checks failed")]
    VerificationFailed { failures: usize },
}

#[cfg(test)]
mod tests;
