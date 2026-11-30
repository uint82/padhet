use std::fs::{self, File, FileTimes};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::extract::{ExtractError, Preserve};
use crate::format::Metadata;

use super::io_error;

#[cfg(unix)]
const MODE_MASK: u32 = 0o7777;
#[cfg(unix)]
const SPECIAL_MODE_BITS: u32 = 0o6000;
#[cfg(windows)]
const FILE_ATTRIBUTE_READONLY: u32 = 0x1;

pub(super) fn apply_directory_metadata(
    directories: &[(PathBuf, Metadata)],
    preserve: Preserve,
) -> Result<(), ExtractError> {
    if preserve == Preserve::None {
        return Ok(());
    }
    for (path, metadata) in directories.iter().rev() {
        let file = open_directory(path)?;
        apply_metadata(&file, path, *metadata, preserve)?;
    }
    Ok(())
}

pub(super) fn apply_metadata(
    file: &File,
    path: &Path,
    metadata: Metadata,
    preserve: Preserve,
) -> Result<(), ExtractError> {
    if matches!(preserve, Preserve::All | Preserve::Mode) {
        set_mode(file, metadata.mode, path)?;
    }
    if preserve == Preserve::All {
        let modified = system_time(metadata.mtime_ms)?;
        file.set_times(FileTimes::new().set_modified(modified))
            .map_err(|source| io_error(path, source))?;
    }
    Ok(())
}

fn system_time(ms: i64) -> Result<SystemTime, ExtractError> {
    let duration = Duration::from_millis(ms.unsigned_abs());
    let time = if ms >= 0 {
        UNIX_EPOCH.checked_add(duration)
    } else {
        UNIX_EPOCH.checked_sub(duration)
    };
    time.ok_or(ExtractError::InvalidTime(ms))
}

#[cfg(unix)]
fn set_mode(file: &File, mode: u32, path: &Path) -> Result<(), ExtractError> {
    use std::os::unix::fs::PermissionsExt;

    let mode = mode & MODE_MASK & !SPECIAL_MODE_BITS;
    file.set_permissions(fs::Permissions::from_mode(mode))
        .map_err(|source| io_error(path, source))
}

#[cfg(windows)]
fn set_mode(file: &File, mode: u32, path: &Path) -> Result<(), ExtractError> {
    let mut permissions = file
        .metadata()
        .map_err(|source| io_error(path, source))?
        .permissions();
    permissions.set_readonly(mode & FILE_ATTRIBUTE_READONLY != 0);
    file.set_permissions(permissions)
        .map_err(|source| io_error(path, source))
}

#[cfg(not(any(unix, windows)))]
fn set_mode(_file: &File, _mode: u32, _path: &Path) -> Result<(), ExtractError> {
    Ok(())
}

#[cfg(unix)]
fn open_directory(path: &Path) -> Result<File, ExtractError> {
    File::open(path).map_err(|source| io_error(path, source))
}

#[cfg(windows)]
fn open_directory(path: &Path) -> Result<File, ExtractError> {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_READ_ATTRIBUTES: u32 = 0x0080;
    const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

    // SetFileTime needs write attributes; read access alone returns access denied.
    fs::OpenOptions::new()
        .read(true)
        .access_mode(FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .map_err(|source| io_error(path, source))
}

#[cfg(not(any(unix, windows)))]
fn open_directory(path: &Path) -> Result<File, ExtractError> {
    File::open(path).map_err(|source| io_error(path, source))
}

#[cfg(unix)]
pub(super) fn create_symlink(target: &str, path: &Path) -> Result<(), ExtractError> {
    std::os::unix::fs::symlink(target, path).map_err(|source| io_error(path, source))
}

#[cfg(windows)]
pub(super) fn create_symlink(target: &str, path: &Path) -> Result<(), ExtractError> {
    let target_path = resolve_link_target(path.parent(), target);
    let is_dir = fs::metadata(target_path).is_ok_and(|metadata| metadata.is_dir());
    let result = if is_dir {
        std::os::windows::fs::symlink_dir(target, path)
    } else {
        std::os::windows::fs::symlink_file(target, path)
    };
    result.map_err(|source| io_error(path, source))
}

#[cfg(not(any(unix, windows)))]
pub(super) fn create_symlink(_target: &str, path: &Path) -> Result<(), ExtractError> {
    Err(io_error(
        path,
        std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "symbolic links are not supported",
        ),
    ))
}

#[cfg(windows)]
fn resolve_link_target(parent: Option<&Path>, target: &str) -> PathBuf {
    let mut path = parent.unwrap_or_else(|| Path::new("")).to_path_buf();
    for component in target.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            _ => path.push(component),
        }
    }
    path
}
