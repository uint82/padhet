//! Path validation for extracting untrusted archives.
//!
//! The checks here are lexical. They reject names that are absolute, contain
//! parent components, or are not portable across platforms. An extractor must
//! still resolve the final filesystem path and verify it stays below the
//! extraction root, because an existing symlink in the destination can redirect
//! a write even when the archive path looks harmless.
//!
//! Hardlink targets name another archive entry, so validate them with
//! [`validate_path`].

use std::error::Error;
use std::fmt;

use crate::format::MAX_PATH_LEN;

const WINDOWS_RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Filesystem rules used to validate archive paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// POSIX rules.
    Unix,
    /// Windows rules, including reserved names and trailing dots.
    Windows,
}

impl Platform {
    /// Returns the platform this build targets.
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// Why an archive path cannot be extracted safely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PathError {
    /// The path is empty.
    Empty,
    /// The path is longer than the format limit.
    TooLong(usize),
    /// The path contains a NUL byte.
    Nul,
    /// The path contains a backslash.
    Backslash,
    /// The path is absolute or starts with a UNC prefix.
    Absolute,
    /// The path starts with a drive letter.
    DrivePrefix,
    /// The path contains an empty component.
    EmptyComponent,
    /// The path contains a `.` component.
    CurrentComponent,
    /// The path contains a `..` component.
    ParentComponent,
    /// A symlink target resolves outside the extraction root.
    EscapesRoot,
    /// The path contains a Windows device name.
    WindowsReserved,
    /// A Windows component ends with a dot or space.
    WindowsTrailingDotOrSpace,
    /// A Windows component contains a colon.
    WindowsColon,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("path is empty"),
            Self::TooLong(len) => write!(f, "path is {len} bytes, limit is {MAX_PATH_LEN}"),
            Self::Nul => f.write_str("path contains a NUL byte"),
            Self::Backslash => f.write_str("path contains a backslash"),
            Self::Absolute => f.write_str("path is absolute"),
            Self::DrivePrefix => f.write_str("path starts with a drive letter"),
            Self::EmptyComponent => f.write_str("path contains an empty component"),
            Self::CurrentComponent => f.write_str("path contains a current-directory component"),
            Self::ParentComponent => f.write_str("path contains a parent-directory component"),
            Self::EscapesRoot => f.write_str("symlink target escapes the extraction root"),
            Self::WindowsReserved => f.write_str("path contains a Windows reserved name"),
            Self::WindowsTrailingDotOrSpace => {
                f.write_str("path component ends with a dot or space")
            }
            Self::WindowsColon => f.write_str("path component contains a colon"),
        }
    }
}

impl Error for PathError {}

/// Validates an entry path for extraction on the current platform.
pub fn validate_path(path: &str) -> Result<(), PathError> {
    validate_path_for(path, Platform::current())
}

/// Validates an entry path for extraction on `platform`.
pub fn validate_path_for(path: &str, platform: Platform) -> Result<(), PathError> {
    validate_basic(path)?;
    reject_rooted(path)?;
    for component in path.split('/') {
        validate_component(component, platform)?;
    }
    Ok(())
}

/// Validates a symlink entry and its target for the current platform.
///
/// The target may contain `..` components as long as the resolved path stays
/// inside the extraction root. Absolute targets are rejected because their
/// result depends on the host root, not on the archive root.
pub fn validate_symlink(path: &str, target: &str) -> Result<(), PathError> {
    validate_symlink_for(path, target, Platform::current())
}

/// Validates a symlink entry and its target for `platform`.
pub fn validate_symlink_for(path: &str, target: &str, platform: Platform) -> Result<(), PathError> {
    validate_path_for(path, platform)?;
    validate_basic(target)?;
    reject_rooted(target)?;
    let mut depth = path.split('/').count() - 1;
    for component in target.split('/') {
        match component {
            "" => return Err(PathError::EmptyComponent),
            "." => {}
            ".." => {
                if depth == 0 {
                    return Err(PathError::EscapesRoot);
                }
                depth -= 1;
            }
            _ => {
                validate_component(component, platform)?;
                depth += 1;
            }
        }
    }
    Ok(())
}

fn validate_basic(value: &str) -> Result<(), PathError> {
    if value.is_empty() {
        return Err(PathError::Empty);
    }
    if value.len() > MAX_PATH_LEN {
        return Err(PathError::TooLong(value.len()));
    }
    if value.as_bytes().contains(&0) {
        return Err(PathError::Nul);
    }
    Ok(())
}

fn reject_rooted(value: &str) -> Result<(), PathError> {
    if value.starts_with('/') || value.starts_with('\\') {
        return Err(PathError::Absolute);
    }
    if has_drive_prefix(value) {
        return Err(PathError::DrivePrefix);
    }
    if value.contains('\\') {
        return Err(PathError::Backslash);
    }
    Ok(())
}

fn has_drive_prefix(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn validate_component(component: &str, platform: Platform) -> Result<(), PathError> {
    if component.is_empty() {
        return Err(PathError::EmptyComponent);
    }
    if component == "." {
        return Err(PathError::CurrentComponent);
    }
    if component == ".." {
        return Err(PathError::ParentComponent);
    }
    if platform == Platform::Windows {
        validate_windows_component(component)?;
    }
    Ok(())
}

fn validate_windows_component(component: &str) -> Result<(), PathError> {
    if component.contains(':') {
        return Err(PathError::WindowsColon);
    }
    if component.ends_with('.') || component.ends_with(' ') {
        return Err(PathError::WindowsTrailingDotOrSpace);
    }
    if is_windows_reserved(component) {
        return Err(PathError::WindowsReserved);
    }
    Ok(())
}

fn is_windows_reserved(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or(component);
    WINDOWS_RESERVED
        .iter()
        .any(|name| stem.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests;
