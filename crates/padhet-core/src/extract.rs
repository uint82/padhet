//! Extraction planning for untrusted archives.
//!
//! A plan resolves the extraction root and validates archive metadata before
//! any file is created. It rejects unsafe paths and link targets, unsupported
//! entry types, path collisions, and archives that exceed the configured
//! resource limits. [`ExtractPlan::extract`] writes the planned entries.
//!
//! Plans are ordered for writing: directories first, then files, hardlinks,
//! and symlinks. Every hardlink target is a regular file entry that appears
//! earlier in the plan.

mod error;
mod paths;
mod plan;
mod write;

#[cfg(test)]
mod tests;

pub use error::{ExtractError, PlanError};

use std::path::{Path, PathBuf};

use crate::format::ReadLimits;
use crate::safety::Platform;

/// Default maximum number of entries in one extraction plan.
pub const DEFAULT_MAX_ENTRIES: u64 = 1_000_000;

/// Default maximum total logical size of extracted files, one tebibyte.
pub const DEFAULT_MAX_TOTAL_SIZE: u64 = 1 << 40;

/// Options for building an extraction plan.
#[derive(Debug, Clone)]
pub struct ExtractOptions {
    /// Extraction root. The directory must exist.
    pub root: PathBuf,
    /// Limits applied to entry data while planning.
    pub read_limits: ReadLimits,
    /// Maximum number of entries in the archive.
    pub max_entries: Option<u64>,
    /// Maximum sum of regular file sizes.
    pub max_total_size: Option<u64>,
    /// Filesystem rules for path validation.
    pub platform: Platform,
    /// Reject paths that differ only by case.
    ///
    /// Defaults to true on Windows and macOS, where common filesystems are
    /// case insensitive.
    pub case_insensitive: bool,
}

impl ExtractOptions {
    /// Creates options for `root` with default limits and platform rules.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            read_limits: ReadLimits::default(),
            max_entries: Some(DEFAULT_MAX_ENTRIES),
            max_total_size: Some(DEFAULT_MAX_TOTAL_SIZE),
            platform: Platform::current(),
            case_insensitive: cfg!(any(windows, target_os = "macos")),
        }
    }
}

/// Policy for destinations that already exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overwrite {
    /// Fail on the first existing destination.
    Fail,
    /// Leave existing destinations untouched and report them as skipped.
    Skip,
    /// Replace existing files and links. Directories are never removed.
    Replace,
}

/// Metadata to apply to extracted entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preserve {
    /// Apply mode and modification time.
    All,
    /// Apply mode only.
    Mode,
    /// Apply neither mode nor modification time.
    None,
}

/// Options for writing a validated extraction plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractWriteOptions {
    /// What to do when a destination already exists.
    pub overwrite: Overwrite,
    /// Which metadata to apply to new entries.
    ///
    /// Setuid and setgid bits are always stripped.
    pub preserve: Preserve,
}

impl Default for ExtractWriteOptions {
    fn default() -> Self {
        Self {
            overwrite: Overwrite::Fail,
            preserve: Preserve::All,
        }
    }
}

/// A validated extraction plan.
#[derive(Debug)]
pub struct ExtractPlan {
    root: PathBuf,
    entries: Vec<PlannedEntry>,
    total_size: u64,
    paths: Vec<String>,
    link_targets: Vec<Option<String>>,
}

/// One entry in an extraction plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlannedEntry {
    /// Index of the entry in `RandomAccessReader::entries`.
    pub index: usize,
    /// What extraction should create for the entry.
    pub kind: PlannedKind,
}

/// The filesystem object extraction should create.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlannedKind {
    /// Create a directory.
    Directory,
    /// Write a regular file.
    File,
    /// Create a symbolic link.
    Symlink,
    /// Create a hardlink to a regular file entry.
    Hardlink {
        /// Index of the target entry.
        target: usize,
    },
}

impl ExtractPlan {
    /// Returns the resolved extraction root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the planned entries in write order.
    pub fn entries(&self) -> &[PlannedEntry] {
        &self.entries
    }

    /// Returns the total logical size of planned regular files.
    pub fn total_size(&self) -> u64 {
        self.total_size
    }
}
