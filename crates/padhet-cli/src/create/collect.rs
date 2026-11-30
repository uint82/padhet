//! Source discovery and portable path mapping for `pdh create`.

use std::ffi::OsStr;
use std::fs::{self, Metadata as FsMetadata};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use padhet_core::format::Metadata;
use padhet_core::safety::{self, PathError, Platform};
use unicode_normalization::UnicodeNormalization;

use crate::error::CliError;

pub(super) struct Entry {
    pub(super) path: String,
    pub(super) source: PathBuf,
    pub(super) is_dir: bool,
    pub(super) metadata: Metadata,
}

pub(super) fn collect(inputs: &[PathBuf], cwd: &Path) -> Result<Vec<Entry>, CliError> {
    let absolute = inputs
        .iter()
        .map(|path| absolute_input(path, cwd))
        .collect::<Result<Vec<_>, _>>()?;
    let root = archive_root(cwd, &absolute, inputs.iter().all(|path| path.is_relative()))?;
    let mut collector = Collector {
        entries: Vec::new(),
    };
    for path in &absolute {
        collector.walk(path, &stored_path(&root, path)?)?;
    }
    collector.entries.sort_by(|a, b| a.path.cmp(&b.path));
    collector.entries.dedup_by(|a, b| a.path == b.path);
    Ok(collector.entries)
}

pub(super) fn absolute_input(path: &Path, cwd: &Path) -> Result<PathBuf, CliError> {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(path_error(path, "input path contains '..'"));
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    Ok(absolute
        .components()
        .filter(|component| !matches!(component, Component::CurDir))
        .collect())
}

pub(super) fn archive_root(
    cwd: &Path,
    inputs: &[PathBuf],
    all_relative: bool,
) -> Result<PathBuf, CliError> {
    if all_relative {
        return Ok(cwd.to_path_buf());
    }
    let first = inputs
        .first()
        .ok_or_else(|| CliError::General("no input paths".into()))?;
    let mut root = first.parent().unwrap_or(first).to_path_buf();
    while inputs
        .iter()
        .any(|path| path == &root || !path.starts_with(&root))
    {
        if !root.pop() {
            return Err(CliError::General("no common input directory".into()));
        }
    }
    Ok(root)
}

pub(super) fn stored_path(root: &Path, absolute: &Path) -> Result<String, CliError> {
    let relative = absolute
        .strip_prefix(root)
        .map_err(|_| path_error(absolute, "input is outside the archive root"))?;
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(name) => parts.push(name.to_str().ok_or_else(|| non_utf8(absolute))?),
            Component::CurDir => {}
            _ => return Err(path_error(absolute, "input path is not portable")),
        }
    }
    normalize(parts.join("/"))
}

fn normalize(path: String) -> Result<String, CliError> {
    let path: String = path.nfc().collect();
    if path.is_empty() {
        return Ok(path);
    }
    safety::validate_path_for(&path, Platform::current()).map_err(|error| match error {
        PathError::TooLong(_) => CliError::SafetyLimit(error.to_string()),
        _ => CliError::General(format!("invalid archive path {path}: {error}")),
    })?;
    Ok(path)
}

pub(super) fn child_stored(parent: &str, name: &OsStr) -> Result<String, CliError> {
    let name = name.to_str().ok_or_else(|| non_utf8(Path::new(name)))?;
    let path = if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    };
    normalize(path)
}

fn path_error(path: &Path, message: &str) -> CliError {
    CliError::General(format!("{message}: {}", path.display()))
}

fn non_utf8(path: &Path) -> CliError {
    CliError::Unsupported(format!("path is not valid UTF-8: {}", path.display()))
}

struct Collector {
    entries: Vec<Entry>,
}

impl Collector {
    fn walk(&mut self, path: &Path, stored: &str) -> Result<(), CliError> {
        let metadata = fs::symlink_metadata(path)?;
        if metadata.is_dir() {
            if !stored.is_empty() {
                self.add(stored, path, true, &metadata)?;
            }
            self.walk_children(path, stored)?;
            return Ok(());
        }
        if metadata.is_file() {
            self.add(stored, path, false, &metadata)?;
            return Ok(());
        }
        eprintln!("pdh: skipping special file: {}", path.display());
        Ok(())
    }

    fn walk_children(&mut self, path: &Path, stored: &str) -> Result<(), CliError> {
        let mut children = fs::read_dir(path)?.collect::<Result<Vec<_>, _>>()?;
        children.sort_by_key(|entry| entry.file_name());
        for child in children {
            let child_path = child.path();
            let child_stored = child_stored(stored, &child.file_name())?;
            self.walk(&child_path, &child_stored)?;
        }
        Ok(())
    }

    fn add(
        &mut self,
        stored: &str,
        source: &Path,
        is_dir: bool,
        metadata: &FsMetadata,
    ) -> Result<(), CliError> {
        self.entries.push(Entry {
            path: stored.to_owned(),
            source: source.to_path_buf(),
            is_dir,
            metadata: portable_metadata(metadata)?,
        });
        Ok(())
    }
}

#[cfg(unix)]
fn portable_parts(metadata: &FsMetadata) -> (u32, Option<u32>, Option<u32>) {
    use std::os::unix::fs::MetadataExt;
    (
        metadata.mode() & 0o7777,
        Some(metadata.uid()),
        Some(metadata.gid()),
    )
}

#[cfg(windows)]
fn portable_parts(metadata: &FsMetadata) -> (u32, Option<u32>, Option<u32>) {
    use std::os::windows::fs::MetadataExt;
    (metadata.file_attributes(), None, None)
}

pub(super) fn portable_metadata(metadata: &FsMetadata) -> Result<Metadata, CliError> {
    let (mode, uid, gid) = portable_parts(metadata);
    Ok(Metadata {
        mode,
        uid,
        gid,
        mtime_ms: timestamp_ms(metadata.modified()?)?,
    })
}

pub(super) fn timestamp_ms(time: SystemTime) -> Result<i64, CliError> {
    let (duration, negative) = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => (duration, false),
        Err(error) => (error.duration(), true),
    };
    let millis = i64::try_from(duration.as_millis())
        .map_err(|_| CliError::General("timestamp is out of range".into()))?;
    Ok(if negative { -millis } else { millis })
}
