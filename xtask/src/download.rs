use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tempfile::NamedTempFile;
use thiserror::Error;

use crate::sha256::{Sha256, Sha256Writer};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const READ_TIMEOUT: Duration = Duration::from_secs(120);
const USER_AGENT: &str = concat!("padhet-xtask/", env!("CARGO_PKG_VERSION"));

pub struct Source<'a> {
    pub url: &'a str,
    pub sha256: Sha256,
    pub size: u64,
}

pub fn fetch(source: &Source<'_>, dest: &Path) -> Result<(), DownloadError> {
    let parent = dest.parent().ok_or_else(|| DownloadError::MissingParent {
        path: dest.to_path_buf(),
    })?;
    fs::create_dir_all(parent).map_err(|source| DownloadError::Io {
        path: parent.to_path_buf(),
        source,
    })?;

    let response = agent()
        .get(source.url)
        .call()
        .map_err(|error| DownloadError::Request {
            url: source.url.to_owned(),
            source: Box::new(error),
        })?;
    let mut temp = NamedTempFile::new_in(parent).map_err(|source| DownloadError::Io {
        path: parent.to_path_buf(),
        source,
    })?;

    copy_verified(response.into_reader(), temp.as_file_mut(), source)?;

    match fs::remove_file(dest) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(DownloadError::Io {
                path: dest.to_path_buf(),
                source,
            });
        }
    }
    temp.persist(dest)
        .map(|_| ())
        .map_err(|error| DownloadError::Persist {
            path: dest.to_path_buf(),
            source: error.error,
        })
}

pub fn copy_verified(
    reader: impl Read,
    writer: impl Write,
    source: &Source<'_>,
) -> Result<(), DownloadError> {
    let mut sink = Sha256Writer::new(writer);
    let mut limited = reader.take(source.size + 1);
    io::copy(&mut limited, &mut sink).map_err(|source_error| DownloadError::Stream {
        url: source.url.to_owned(),
        source: source_error,
    })?;
    sink.flush().map_err(|source_error| DownloadError::Stream {
        url: source.url.to_owned(),
        source: source_error,
    })?;

    let written = sink.written();
    if written != source.size {
        return Err(DownloadError::Size {
            url: source.url.to_owned(),
            expected: source.size,
            actual: written,
        });
    }

    let actual = sink.finish();
    if actual != source.sha256 {
        return Err(DownloadError::Checksum {
            url: source.url.to_owned(),
            expected: source.sha256,
            actual,
        });
    }
    Ok(())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(CONNECT_TIMEOUT)
        .timeout_read(READ_TIMEOUT)
        .user_agent(USER_AGENT)
        .build()
}

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("download {url}: {source}")]
    Request {
        url: String,
        #[source]
        source: Box<ureq::Error>,
    },
    #[error("download {url}: {source}")]
    Stream { url: String, source: io::Error },
    #[error("download {url}: expected {expected} bytes, got {actual}")]
    Size {
        url: String,
        expected: u64,
        actual: u64,
    },
    #[error("download {url}: expected sha256 {expected}, got {actual}")]
    Checksum {
        url: String,
        expected: Sha256,
        actual: Sha256,
    },
    #[error("io {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("persist {path}: {source}")]
    Persist { path: PathBuf, source: io::Error },
    #[error("download destination `{path}` has no parent")]
    MissingParent { path: PathBuf },
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const HELLO_SHA256: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn source(sha256: &str, size: u64) -> Source<'static> {
        Source {
            url: "https://example.com/data",
            sha256: Sha256::parse(sha256).expect("valid hash"),
            size,
        }
    }

    #[test]
    fn copy_verified_copies_matching_bytes() {
        let source = source(HELLO_SHA256, 5);
        let mut output = Vec::new();
        copy_verified(Cursor::new(b"hello"), &mut output, &source).expect("verified copy");
        assert_eq!(output, b"hello");
    }

    #[test]
    fn copy_verified_rejects_a_bad_checksum() {
        let source = source(HELLO_SHA256, 5);
        assert!(matches!(
            copy_verified(Cursor::new(b"world"), Vec::new(), &source),
            Err(DownloadError::Checksum { .. })
        ));
    }

    #[test]
    fn copy_verified_rejects_short_input() {
        let source = source(HELLO_SHA256, 5);
        assert!(matches!(
            copy_verified(Cursor::new(b"hell"), Vec::new(), &source),
            Err(DownloadError::Size { actual: 4, .. })
        ));
    }

    #[test]
    fn copy_verified_rejects_long_input() {
        let source = source(HELLO_SHA256, 4);
        assert!(matches!(
            copy_verified(Cursor::new(b"hello"), Vec::new(), &source),
            Err(DownloadError::Size { actual: 5, .. })
        ));
    }

    #[test]
    fn copy_verified_accepts_empty_input() {
        let source = source(EMPTY_SHA256, 0);
        copy_verified(Cursor::new(b""), Vec::new(), &source).expect("verified copy");
    }
}
