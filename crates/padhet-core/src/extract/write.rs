use std::fs;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

use crate::format::{EntryType, Metadata, RandomAccessReader};

use super::{ExtractError, ExtractPlan, PlannedKind};
use meta::{apply_directory_metadata, apply_metadata, create_symlink};
use path::{ensure_absent, ensure_parent, entry_destination, remove_path};
use temp::TempFile;

mod meta;
mod path;
mod temp;

#[cfg(test)]
mod tests;

impl ExtractPlan {
    /// Writes every planned entry below the extraction root.
    ///
    /// Existing destinations are not replaced. Files are written to a
    /// temporary file in the destination directory and renamed into place.
    /// Setuid and setgid bits are stripped. Symbolic link timestamps are not
    /// applied because portable no-follow support is unavailable.
    pub fn extract<R: Read + Seek>(
        &self,
        reader: &mut RandomAccessReader<R>,
    ) -> Result<(), ExtractError> {
        check_reader(self, reader)?;
        let mut state = State::default();
        if let Err(error) = write_entries(self, reader, &mut state) {
            return Err(state.cleanup(error));
        }
        Ok(())
    }
}

#[derive(Default)]
struct State {
    created: Vec<PathBuf>,
    directories: Vec<(PathBuf, Metadata)>,
}

impl State {
    fn record(&mut self, path: PathBuf) {
        self.created.push(path);
    }

    fn record_directory(&mut self, path: PathBuf, metadata: Metadata) {
        self.directories.push((path, metadata));
    }

    fn cleanup(self, error: ExtractError) -> ExtractError {
        let mut failure = None;
        for path in self.created.iter().rev() {
            if let Err(source) = remove_path(path) {
                failure.get_or_insert((path.clone(), source));
            }
        }
        match failure {
            Some((path, source)) => ExtractError::Cleanup {
                path,
                source,
                original: Box::new(error),
            },
            None => error,
        }
    }
}

fn write_entries<R: Read + Seek>(
    plan: &ExtractPlan,
    reader: &mut RandomAccessReader<R>,
    state: &mut State,
) -> Result<(), ExtractError> {
    for planned in plan.entries() {
        match planned.kind {
            PlannedKind::Directory => write_directory(plan.root(), reader, planned.index, state)?,
            PlannedKind::File => write_file(plan.root(), reader, planned.index, state)?,
            PlannedKind::Hardlink { target } => {
                write_hardlink(plan.root(), reader, planned.index, target, state)?
            }
            PlannedKind::Symlink => write_symlink(plan.root(), reader, planned.index, state)?,
        }
    }
    apply_directory_metadata(&state.directories)
}

fn write_directory<R: Read + Seek>(
    root: &Path,
    reader: &RandomAccessReader<R>,
    index: usize,
    state: &mut State,
) -> Result<(), ExtractError> {
    let (path, metadata) = entry_path_metadata(reader, index)?;
    let destination = entry_destination(root, &path);
    ensure_parent(root, &destination, state)?;
    if path::ensure_directory(&destination, state)? {
        state.record_directory(destination, metadata);
    }
    Ok(())
}

fn write_file<R: Read + Seek>(
    root: &Path,
    reader: &mut RandomAccessReader<R>,
    index: usize,
    state: &mut State,
) -> Result<(), ExtractError> {
    let (path, metadata) = entry_path_metadata(reader, index)?;
    let destination = entry_destination(root, &path);
    ensure_parent(root, &destination, state)?;
    ensure_absent(&destination)?;
    let parent = destination
        .parent()
        .ok_or_else(|| ExtractError::UnsafePath(destination.clone()))?;
    let (mut temp, mut file) = TempFile::create(parent)?;
    let data = reader
        .read_entry(index)
        .map_err(|source| ExtractError::Read {
            path: path.clone(),
            source,
        })?;
    file.write_all(&data)
        .map_err(|source| io_error(temp.path(), source))?;
    apply_metadata(&file, temp.path(), metadata)?;
    file.sync_all()
        .map_err(|source| io_error(temp.path(), source))?;
    drop(file);
    ensure_absent(&destination)?;
    fs::rename(temp.path(), &destination).map_err(|source| io_error(temp.path(), source))?;
    temp.keep();
    state.record(destination);
    Ok(())
}

fn write_hardlink<R: Read + Seek>(
    root: &Path,
    reader: &RandomAccessReader<R>,
    index: usize,
    target_index: usize,
    state: &mut State,
) -> Result<(), ExtractError> {
    let (path, target) = {
        let entries = reader.entries();
        let link = entries.get(index).ok_or(ExtractError::Mismatch)?;
        let target = entries
            .get(target_index)
            .ok_or(ExtractError::Mismatch)?
            .path
            .clone();
        (link.path.clone(), target)
    };
    let destination = entry_destination(root, &path);
    let target = entry_destination(root, &target);
    ensure_parent(root, &destination, state)?;
    ensure_absent(&destination)?;
    let metadata = fs::symlink_metadata(&target).map_err(|source| io_error(&target, source))?;
    if !metadata.is_file() {
        return Err(ExtractError::UnsafePath(target));
    }
    fs::hard_link(&target, &destination).map_err(|source| io_error(&destination, source))?;
    state.record(destination);
    Ok(())
}

fn write_symlink<R: Read + Seek>(
    root: &Path,
    reader: &RandomAccessReader<R>,
    index: usize,
    state: &mut State,
) -> Result<(), ExtractError> {
    let (path, target) = {
        let entry = reader.entries().get(index).ok_or(ExtractError::Mismatch)?;
        let target = entry.link_target.clone().ok_or(ExtractError::Mismatch)?;
        (entry.path.clone(), target)
    };
    let destination = entry_destination(root, &path);
    ensure_parent(root, &destination, state)?;
    ensure_absent(&destination)?;
    create_symlink(&target, &destination)?;
    state.record(destination);
    Ok(())
}

fn entry_path_metadata<R: Read + Seek>(
    reader: &RandomAccessReader<R>,
    index: usize,
) -> Result<(String, Metadata), ExtractError> {
    let entry = reader.entries().get(index).ok_or(ExtractError::Mismatch)?;
    Ok((entry.path.clone(), entry.metadata))
}

fn check_reader<R: Read + Seek>(
    plan: &ExtractPlan,
    reader: &RandomAccessReader<R>,
) -> Result<(), ExtractError> {
    let archive = reader.entries();
    if archive.len() != plan.entries.len()
        || archive.len() != plan.paths.len()
        || archive.len() != plan.link_targets.len()
    {
        return Err(ExtractError::Mismatch);
    }
    for (index, entry) in archive.iter().enumerate() {
        if entry.path != plan.paths[index] || entry.link_target != plan.link_targets[index] {
            return Err(ExtractError::Mismatch);
        }
    }
    for planned in &plan.entries {
        let entry = archive.get(planned.index).ok_or(ExtractError::Mismatch)?;
        let matches = match planned.kind {
            PlannedKind::Directory => entry.entry_type == EntryType::Directory,
            PlannedKind::File => entry.entry_type == EntryType::File,
            PlannedKind::Symlink => {
                entry.entry_type == EntryType::Symlink && entry.link_target.is_some()
            }
            PlannedKind::Hardlink { target } => {
                entry.entry_type == EntryType::Hardlink
                    && archive
                        .get(target)
                        .is_some_and(|target| target.entry_type == EntryType::File)
            }
        };
        if !matches {
            return Err(ExtractError::Mismatch);
        }
    }
    Ok(())
}

fn io_error(path: impl Into<PathBuf>, source: io::Error) -> ExtractError {
    ExtractError::Io {
        path: path.into(),
        source,
    }
}
