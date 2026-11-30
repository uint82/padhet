use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::extract::ExtractError;

use super::{State, io_error};

pub(super) fn entry_destination(root: &Path, path: &str) -> PathBuf {
    let mut destination = root.to_path_buf();
    for component in path.split('/') {
        destination.push(component);
    }
    destination
}

pub(super) fn ensure_parent(
    root: &Path,
    destination: &Path,
    state: &mut State,
) -> Result<(), ExtractError> {
    let parent = destination
        .parent()
        .ok_or_else(|| ExtractError::UnsafePath(destination.to_owned()))?;
    let relative = parent
        .strip_prefix(root)
        .map_err(|_| ExtractError::UnsafePath(parent.to_owned()))?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(ExtractError::UnsafePath(current));
        };
        current.push(name);
        ensure_directory(&current, state)?;
    }
    Ok(())
}

pub(super) fn ensure_directory(path: &Path, state: &mut State) -> Result<bool, ExtractError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(ExtractError::UnsafePath(path.to_owned()))
        }
        Ok(metadata) if metadata.is_dir() => Ok(false),
        Ok(_) => Err(ExtractError::Exists(path.to_owned())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => create_directory(path, state),
        Err(source) => Err(io_error(path, source)),
    }
}

fn create_directory(path: &Path, state: &mut State) -> Result<bool, ExtractError> {
    match fs::create_dir(path) {
        Ok(()) => {
            state.record(path.to_owned());
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let metadata = fs::symlink_metadata(path).map_err(|source| io_error(path, source))?;
            if metadata.is_dir() {
                Ok(false)
            } else {
                Err(ExtractError::Exists(path.to_owned()))
            }
        }
        Err(source) => Err(io_error(path, source)),
    }
}

pub(super) fn existing_destination(path: &Path) -> Result<Option<fs::Metadata>, ExtractError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(io_error(path, source)),
    }
}

pub(super) fn is_replaceable(path: &Path) -> Result<bool, ExtractError> {
    Ok(existing_destination(path)?.is_some_and(|metadata| !metadata.is_dir()))
}

pub(super) fn remove_path(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}
