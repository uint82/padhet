use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};

use thiserror::Error;
use zip::ZipArchive;

use crate::manifest::validate_relative_path;

const MAX_ENTRIES: usize = 10_000;
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;

pub fn extract_zip(reader: impl Read + Seek, dest: &Path) -> Result<(), ExtractError> {
    let mut archive = ZipArchive::new(reader).map_err(|source| ExtractError::Zip {
        path: dest.to_path_buf(),
        source,
    })?;
    if archive.len() > MAX_ENTRIES {
        return Err(ExtractError::TooManyEntries {
            path: dest.to_path_buf(),
        });
    }

    let mut seen = HashSet::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|source| ExtractError::Zip {
                path: dest.to_path_buf(),
                source,
            })?;
        let raw_name = entry.name();
        let name = raw_name.strip_suffix('/').unwrap_or(raw_name).to_owned();
        validate_relative_path(&name)
            .map_err(|_| ExtractError::UnsafeEntry { name: name.clone() })?;
        if entry.is_symlink() {
            return Err(ExtractError::Symlink { name });
        }
        if !seen.insert(name.clone()) {
            return Err(ExtractError::DuplicateEntry { name });
        }

        let path = dest.join(&name);
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|source| ExtractError::Io { path, source })?;
            continue;
        }

        if entry.size() > MAX_FILE_BYTES {
            return Err(ExtractError::EntryTooLarge { name });
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| ExtractError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let mut output = File::create(&path).map_err(|source| ExtractError::Io {
            path: path.clone(),
            source,
        })?;
        let mut limited = entry.take(MAX_FILE_BYTES + 1);
        let written = io::copy(&mut limited, &mut output).map_err(|source| ExtractError::Io {
            path: path.clone(),
            source,
        })?;
        if written > MAX_FILE_BYTES {
            return Err(ExtractError::EntryTooLarge { name });
        }

        total = total.saturating_add(written);
        if total > MAX_TOTAL_BYTES {
            return Err(ExtractError::ArchiveTooLarge {
                path: dest.to_path_buf(),
            });
        }
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum ExtractError {
    #[error("io {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("zip {path}: {source}")]
    Zip {
        path: PathBuf,
        source: zip::result::ZipError,
    },
    #[error("unsafe zip entry `{name}`")]
    UnsafeEntry { name: String },
    #[error("zip entry `{name}` is a symlink")]
    Symlink { name: String },
    #[error("zip entry `{name}` appears twice")]
    DuplicateEntry { name: String },
    #[error("zip archive `{path}` has too many entries")]
    TooManyEntries { path: PathBuf },
    #[error("zip entry `{name}` is too large")]
    EntryTooLarge { name: String },
    #[error("zip archive `{path}` is too large")]
    ArchiveTooLarge { path: PathBuf },
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    fn zip_with(entries: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).expect("start file");
            writer.write_all(data).expect("write file");
        }
        writer.finish().expect("finish zip")
    }

    #[test]
    fn extract_zip_writes_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let archive = zip_with(&[("a.txt", b"alpha"), ("dir/b.txt", b"beta")]);
        extract_zip(archive, dir.path()).expect("extract");
        assert_eq!(fs::read(dir.path().join("a.txt")).expect("read"), b"alpha");
        assert_eq!(
            fs::read(dir.path().join("dir/b.txt")).expect("read"),
            b"beta"
        );
    }

    #[test]
    fn extract_zip_rejects_parent_traversal() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            extract_zip(zip_with(&[("../escape", b"x")]), dir.path()),
            Err(ExtractError::UnsafeEntry { .. })
        ));
    }

    #[test]
    fn extract_zip_rejects_absolute_paths() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            extract_zip(zip_with(&[("/escape", b"x")]), dir.path()),
            Err(ExtractError::UnsafeEntry { .. })
        ));
    }

    #[test]
    fn extract_zip_rejects_backslashes() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert!(matches!(
            extract_zip(zip_with(&[("a\\b", b"x")]), dir.path()),
            Err(ExtractError::UnsafeEntry { .. })
        ));
    }

    #[test]
    fn extract_zip_rejects_symlinks() {
        let dir = tempfile::tempdir().expect("temp dir");
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        writer
            .add_symlink("link", "target", SimpleFileOptions::default())
            .expect("add symlink");
        let archive = writer.finish().expect("finish zip");
        assert!(matches!(
            extract_zip(archive, dir.path()),
            Err(ExtractError::Symlink { .. })
        ));
    }

    #[test]
    fn extract_zip_accepts_directory_entries() {
        let dir = tempfile::tempdir().expect("temp dir");
        extract_zip(
            zip_with(&[("dir/", b""), ("dir/file", b"data")]),
            dir.path(),
        )
        .expect("extract");
        assert_eq!(
            fs::read(dir.path().join("dir/file")).expect("read"),
            b"data"
        );
    }
}
