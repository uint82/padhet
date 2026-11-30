use std::fs;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};

use crate::format::{Metadata, RandomAccessReader};

use super::{ExtractError, ExtractPlan, ExtractWriteOptions, Overwrite, PlannedKind, Preserve};
use check::check_reader;
use meta::{apply_directory_metadata, apply_metadata, create_symlink};
use path::{ensure_parent, entry_destination, existing_destination, remove_path};
use temp::TempFile;

mod check;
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
        self.extract_with(reader, &ExtractWriteOptions::default())
            .map(|_| ())
    }

    /// Writes every planned entry with explicit overwrite and metadata options.
    ///
    /// Returns the destinations that were left in place by
    /// [`Overwrite::Skip`].
    pub fn extract_with<R: Read + Seek>(
        &self,
        reader: &mut RandomAccessReader<R>,
        options: &ExtractWriteOptions,
    ) -> Result<Vec<PathBuf>, ExtractError> {
        check_reader(self, reader)?;
        let mut state = State::new(*options);
        if let Err(error) = write_entries(self, reader, &mut state) {
            return Err(state.cleanup(error));
        }
        Ok(state.skipped)
    }

    /// Returns existing destinations that [`Overwrite::Replace`] would replace.
    ///
    /// Directories are excluded because extraction never removes them.
    pub fn replaceable_destinations(&self) -> Result<Vec<PathBuf>, ExtractError> {
        let mut destinations = Vec::new();
        for planned in &self.entries {
            if planned.kind == PlannedKind::Directory {
                continue;
            }
            let destination = entry_destination(&self.root, &self.paths[planned.index]);
            if path::is_replaceable(&destination)? {
                destinations.push(destination);
            }
        }
        Ok(destinations)
    }
}

struct State {
    created: Vec<PathBuf>,
    directories: Vec<(PathBuf, Metadata)>,
    overwrite: Overwrite,
    preserve: Preserve,
    skipped: Vec<PathBuf>,
}

impl State {
    fn new(options: ExtractWriteOptions) -> Self {
        Self {
            created: Vec::new(),
            directories: Vec::new(),
            overwrite: options.overwrite,
            preserve: options.preserve,
            skipped: Vec::new(),
        }
    }

    fn record(&mut self, path: PathBuf) {
        self.created.push(path);
    }

    fn record_directory(&mut self, path: PathBuf, metadata: Metadata) {
        self.directories.push((path, metadata));
    }

    fn skip(&mut self, path: &Path) {
        self.skipped.push(path.to_owned());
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
    apply_directory_metadata(&state.directories, state.preserve)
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
    if !check_destination(&destination, state)? {
        return Ok(());
    }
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
    apply_metadata(&file, temp.path(), metadata, state.preserve)?;
    file.sync_all()
        .map_err(|source| io_error(temp.path(), source))?;
    drop(file);
    if !replace_destination(&destination, state)? {
        return Ok(());
    }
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
    let metadata = fs::symlink_metadata(&target).map_err(|source| io_error(&target, source))?;
    if !metadata.is_file() {
        return Err(ExtractError::UnsafePath(target));
    }
    if !replace_destination(&destination, state)? {
        return Ok(());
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
    if !replace_destination(&destination, state)? {
        return Ok(());
    }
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

fn check_destination(path: &Path, state: &mut State) -> Result<bool, ExtractError> {
    match destination_action(path, state)? {
        DestinationAction::Skip => Ok(false),
        DestinationAction::Write | DestinationAction::Replace => Ok(true),
    }
}

fn replace_destination(path: &Path, state: &mut State) -> Result<bool, ExtractError> {
    match destination_action(path, state)? {
        DestinationAction::Skip => Ok(false),
        DestinationAction::Write => Ok(true),
        DestinationAction::Replace => {
            remove_path(path).map_err(|source| io_error(path, source))?;
            Ok(true)
        }
    }
}

fn destination_action(path: &Path, state: &mut State) -> Result<DestinationAction, ExtractError> {
    let Some(metadata) = existing_destination(path)? else {
        return Ok(DestinationAction::Write);
    };
    if metadata.is_dir() {
        return Err(ExtractError::Exists(path.to_owned()));
    }
    match state.overwrite {
        Overwrite::Fail => Err(ExtractError::Exists(path.to_owned())),
        Overwrite::Skip => {
            state.skip(path);
            Ok(DestinationAction::Skip)
        }
        Overwrite::Replace => Ok(DestinationAction::Replace),
    }
}

enum DestinationAction {
    Write,
    Replace,
    Skip,
}

fn io_error(path: impl Into<PathBuf>, source: io::Error) -> ExtractError {
    ExtractError::Io {
        path: path.into(),
        source,
    }
}
