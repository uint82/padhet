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
