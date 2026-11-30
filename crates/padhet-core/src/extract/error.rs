use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::format::{EntryType, ReadError};
use crate::safety::PathError;

/// Why an extraction plan could not be built.
#[derive(Debug)]
#[non_exhaustive]
pub enum PlanError {
    /// The extraction root could not be resolved.
    Root {
        /// Root path supplied by the caller.
        path: PathBuf,
        /// Underlying filesystem error.
        source: io::Error,
    },
    /// The extraction root exists but is not a directory.
    RootNotDirectory(PathBuf),
    /// The archive could not be read.
    Read(ReadError),
    /// An entry path is not safe to extract.
    Path {
        /// Unsafe entry path.
        path: String,
        /// Why the path was rejected.
        cause: PathError,
    },
    /// A link target is not safe to extract.
    Link {
        /// Link entry path.
        path: String,
        /// Link target.
        target: String,
        /// Why the target was rejected.
        cause: PathError,
    },
    /// An entry type cannot be extracted.
    UnsupportedEntry {
        /// Entry path.
        path: String,
        /// Entry type.
        entry_type: EntryType,
    },
    /// Two entries use the same path.
    DuplicatePath(String),
    /// Two entry paths cannot exist together.
    PathConflict {
        /// Conflicting entry path.
        path: String,
        /// Existing entry that conflicts with it.
        other: String,
    },
    /// A link entry has no target.
    MissingLinkTarget(String),
    /// A hardlink target names no extracted entry.
    HardlinkTargetMissing {
        /// Hardlink entry path.
        path: String,
        /// Target path.
        target: String,
    },
    /// A hardlink target is not a regular file.
    HardlinkTargetNotFile {
        /// Hardlink entry path.
        path: String,
        /// Target path.
        target: String,
        /// Target entry type.
        entry_type: EntryType,
    },
    /// A configured resource limit was exceeded.
    LimitExceeded(&'static str),
}

impl PlanError {
    pub(super) fn from_read(error: ReadError) -> Self {
        match error {
            ReadError::LimitExceeded(what) => Self::LimitExceeded(what),
            other => Self::Read(other),
        }
    }
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Root { path, source } => {
                write!(
                    f,
                    "cannot resolve extraction root `{}`: {source}",
                    path.display()
                )
            }
            Self::RootNotDirectory(path) => {
                write!(f, "extraction root `{}` is not a directory", path.display())
            }
            Self::Read(error) => write!(f, "cannot read archive: {error}"),
            Self::Path { path, cause } => write!(f, "unsafe path `{path}`: {cause}"),
            Self::Link {
                path,
                target,
                cause,
            } => write!(f, "unsafe link `{path}` -> `{target}`: {cause}"),
            Self::UnsupportedEntry { path, entry_type } => {
                write!(
                    f,
                    "cannot extract {} entry `{path}`",
                    entry_type_name(*entry_type)
                )
            }
            Self::DuplicatePath(path) => write!(f, "duplicate entry path `{path}`"),
            Self::PathConflict { path, other } => {
                write!(f, "entry `{path}` conflicts with `{other}`")
            }
            Self::MissingLinkTarget(path) => write!(f, "entry `{path}` has no link target"),
            Self::HardlinkTargetMissing { path, target } => {
                write!(f, "hardlink `{path}` targets missing entry `{target}`")
            }
            Self::HardlinkTargetNotFile {
                path,
                target,
                entry_type,
            } => write!(
                f,
                "hardlink `{path}` targets {} entry `{target}`",
                entry_type_name(*entry_type)
            ),
            Self::LimitExceeded(what) => write!(f, "extraction limit exceeded: {what}"),
        }
    }
}

impl Error for PlanError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Root { source, .. } => Some(source),
            Self::Read(error) => Some(error),
            Self::Path { cause, .. } | Self::Link { cause, .. } => Some(cause),
            _ => None,
        }
    }
}

/// Why planned entries could not be extracted.
#[derive(Debug)]
#[non_exhaustive]
pub enum ExtractError {
    /// An entry's data could not be read.
    Read {
        /// Entry path.
        path: String,
        /// Underlying archive error.
        source: ReadError,
    },
    /// A filesystem operation failed.
    Io {
        /// Destination path.
        path: PathBuf,
        /// Underlying filesystem error.
        source: io::Error,
    },
    /// A destination path already exists.
    Exists(PathBuf),
    /// A destination component is not a real directory.
    UnsafePath(PathBuf),
    /// A modification time cannot be represented.
    InvalidTime(i64),
    /// The plan does not describe the supplied archive reader.
    Mismatch,
    /// Extraction failed and cleanup also failed.
    Cleanup {
        /// Path that could not be removed.
        path: PathBuf,
        /// Underlying cleanup error.
        source: io::Error,
        /// Extraction error that triggered cleanup.
        original: Box<ExtractError>,
    },
}

impl fmt::Display for ExtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => {
                write!(f, "cannot read entry `{path}`: {source}")
            }
            Self::Io { path, source } => {
                write!(f, "cannot write `{}`: {source}", path.display())
            }
            Self::Exists(path) => {
                write!(f, "destination `{}` already exists", path.display())
            }
            Self::UnsafePath(path) => {
                write!(
                    f,
                    "destination `{}` is not a safe directory",
                    path.display()
                )
            }
            Self::InvalidTime(ms) => {
                write!(f, "cannot represent modification time {ms} ms")
            }
            Self::Mismatch => f.write_str("extraction plan does not match the archive"),
            Self::Cleanup {
                path,
                source,
                original,
            } => write!(
                f,
                "cannot remove `{}` after extraction failed: {source} ({original})",
                path.display()
            ),
        }
    }
}

impl Error for ExtractError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { source, .. } => Some(source),
            Self::Io { source, .. } | Self::Cleanup { source, .. } => Some(source),
            _ => None,
        }
    }
}

fn entry_type_name(entry_type: EntryType) -> &'static str {
    match entry_type {
        EntryType::File => "file",
        EntryType::Directory => "directory",
        EntryType::Symlink => "symlink",
        EntryType::Hardlink => "hardlink",
        EntryType::Fifo => "fifo",
        EntryType::Socket => "socket",
        EntryType::BlockDevice => "block device",
        EntryType::CharDevice => "character device",
    }
}
