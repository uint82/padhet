use std::fs;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

use crate::format::{Entry, EntryType, RandomAccessReader, ReadLimits};
use crate::safety::{self, Platform};

use super::paths::PathIndex;
use super::{ExtractOptions, ExtractPlan, PlanError, PlannedEntry, PlannedKind};

impl ExtractPlan {
    /// Validates `reader` and builds a plan for `options`.
    ///
    /// The root must exist and be a directory. This function does not create
    /// or change any files.
    pub fn build<R: Read + Seek>(
        reader: &mut RandomAccessReader<R>,
        options: &ExtractOptions,
    ) -> Result<Self, PlanError> {
        let root = resolve_root(&options.root)?;
        let collected = {
            let entries = reader.entries();
            check_entry_count(entries.len(), options.max_entries)?;
            collect(entries, options)?
        };
        let hardlinks = {
            let entries = reader.entries();
            resolve_hardlinks(entries, &collected.paths, &collected.hardlinks)?
        };
        check_ratios(reader, &collected.files, options.read_limits.max_ratio)?;
        let total_size = collected.total_size;
        let (entries, paths, link_targets) = {
            let archive = reader.entries();
            (
                order_entries(archive, collected, &hardlinks),
                archive.iter().map(|entry| entry.path.clone()).collect(),
                archive
                    .iter()
                    .map(|entry| entry.link_target.clone())
                    .collect(),
            )
        };
        Ok(Self {
            root,
            entries,
            total_size,
            paths,
            link_targets,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Directory,
    File,
    Symlink,
    Hardlink,
}

struct Collected {
    directories: Vec<usize>,
    files: Vec<usize>,
    hardlinks: Vec<usize>,
    symlinks: Vec<usize>,
    total_size: u64,
    paths: PathIndex,
}

impl Collected {
    fn new(capacity: usize, case_insensitive: bool) -> Self {
        Self {
            directories: Vec::new(),
            files: Vec::new(),
            hardlinks: Vec::new(),
            symlinks: Vec::new(),
            total_size: 0,
            paths: PathIndex::new(case_insensitive, capacity),
        }
    }

    fn push(&mut self, index: usize, phase: Phase) {
        match phase {
            Phase::Directory => self.directories.push(index),
            Phase::File => self.files.push(index),
            Phase::Symlink => self.symlinks.push(index),
            Phase::Hardlink => self.hardlinks.push(index),
        }
    }
}

fn collect(entries: &[Entry], options: &ExtractOptions) -> Result<Collected, PlanError> {
    let mut collected = Collected::new(entries.len(), options.case_insensitive);
    for (index, entry) in entries.iter().enumerate() {
        let phase = validate_entry(entry, options)?;
        collected.paths.insert(entries, index)?;
        if phase == Phase::File {
            check_entry_size(entry.size, options.read_limits.max_entry_size)?;
            collected.total_size =
                add_total_size(collected.total_size, entry.size, options.max_total_size)?;
        }
        collected.push(index, phase);
    }
    Ok(collected)
}

fn validate_entry(entry: &Entry, options: &ExtractOptions) -> Result<Phase, PlanError> {
    safety::validate_path_for(&entry.path, options.platform).map_err(|cause| PlanError::Path {
        path: entry.path.clone(),
        cause,
    })?;
    let phase = phase_for(entry.entry_type).ok_or_else(|| PlanError::UnsupportedEntry {
        path: entry.path.clone(),
        entry_type: entry.entry_type,
    })?;
    match phase {
        Phase::Symlink => validate_symlink(entry, options.platform)?,
        Phase::Hardlink => validate_hardlink(entry, options.platform)?,
        Phase::Directory | Phase::File => {}
    }
    Ok(phase)
}

fn phase_for(entry_type: EntryType) -> Option<Phase> {
    match entry_type {
        EntryType::Directory => Some(Phase::Directory),
        EntryType::File => Some(Phase::File),
        EntryType::Symlink => Some(Phase::Symlink),
        EntryType::Hardlink => Some(Phase::Hardlink),
        EntryType::Fifo | EntryType::Socket | EntryType::BlockDevice | EntryType::CharDevice => {
            None
        }
    }
}

fn resolve_root(path: &Path) -> Result<PathBuf, PlanError> {
    let root = fs::canonicalize(path).map_err(|source| PlanError::Root {
        path: path.to_owned(),
        source,
    })?;
    let metadata = fs::metadata(&root).map_err(|source| PlanError::Root {
        path: root.clone(),
        source,
    })?;
    if !metadata.is_dir() {
        return Err(PlanError::RootNotDirectory(root));
    }
    Ok(root)
}

fn check_entry_count(count: usize, limit: Option<u64>) -> Result<(), PlanError> {
    if limit.is_some_and(|limit| count as u64 > limit) {
        return Err(PlanError::LimitExceeded("entry count"));
    }
    Ok(())
}

fn check_entry_size(size: u64, limit: Option<u64>) -> Result<(), PlanError> {
    if limit.is_some_and(|limit| size > limit) {
        return Err(PlanError::LimitExceeded("entry size"));
    }
    Ok(())
}

fn add_total_size(total: u64, size: u64, limit: Option<u64>) -> Result<u64, PlanError> {
    let total = total
        .checked_add(size)
        .ok_or(PlanError::LimitExceeded("total size"))?;
    if limit.is_some_and(|limit| total > limit) {
        return Err(PlanError::LimitExceeded("total size"));
    }
    Ok(total)
}

fn validate_symlink(entry: &Entry, platform: Platform) -> Result<(), PlanError> {
    let target = entry
        .link_target
        .as_deref()
        .ok_or_else(|| PlanError::MissingLinkTarget(entry.path.clone()))?;
    safety::validate_symlink_for(&entry.path, target, platform).map_err(|cause| PlanError::Link {
        path: entry.path.clone(),
        target: target.to_owned(),
        cause,
    })
}

fn validate_hardlink(entry: &Entry, platform: Platform) -> Result<(), PlanError> {
    let target = entry
        .link_target
        .as_deref()
        .ok_or_else(|| PlanError::MissingLinkTarget(entry.path.clone()))?;
    safety::validate_path_for(target, platform).map_err(|cause| PlanError::Link {
        path: entry.path.clone(),
        target: target.to_owned(),
        cause,
    })
}

fn resolve_hardlinks(
    entries: &[Entry],
    paths: &PathIndex,
    hardlinks: &[usize],
) -> Result<Vec<(usize, usize)>, PlanError> {
    let mut resolved = Vec::with_capacity(hardlinks.len());
    for &index in hardlinks {
        let entry = &entries[index];
        let target = entry
            .link_target
            .as_deref()
            .ok_or_else(|| PlanError::MissingLinkTarget(entry.path.clone()))?;
        let target_index = paths
            .find(target)
            .ok_or_else(|| PlanError::HardlinkTargetMissing {
                path: entry.path.clone(),
                target: target.to_owned(),
            })?;
        let target_entry = &entries[target_index];
        if target_entry.entry_type != EntryType::File {
            return Err(PlanError::HardlinkTargetNotFile {
                path: entry.path.clone(),
                target: target.to_owned(),
                entry_type: target_entry.entry_type,
            });
        }
        resolved.push((index, target_index));
    }
    Ok(resolved)
}

fn check_ratios<R: Read + Seek>(
    reader: &mut RandomAccessReader<R>,
    files: &[usize],
    max_ratio: Option<u64>,
) -> Result<(), PlanError> {
    let Some(max_ratio) = max_ratio else {
        return Ok(());
    };
    let limits = ReadLimits {
        max_entry_size: None,
        max_ratio: Some(max_ratio),
    };
    for &index in files {
        let size = reader.entries()[index].size;
        let stored = reader.stored_len(index).map_err(PlanError::Read)?;
        limits
            .check_entry(size, stored)
            .map_err(PlanError::from_read)?;
    }
    Ok(())
}

fn order_entries(
    entries: &[Entry],
    mut collected: Collected,
    hardlinks: &[(usize, usize)],
) -> Vec<PlannedEntry> {
    sort_directories(entries, &mut collected.directories);
    let mut planned = Vec::with_capacity(entries.len());
    planned.extend(planned_entries(
        collected.directories,
        PlannedKind::Directory,
    ));
    planned.extend(planned_entries(collected.files, PlannedKind::File));
    planned.extend(planned_hardlinks(hardlinks));
    planned.extend(planned_entries(collected.symlinks, PlannedKind::Symlink));
    planned
}

fn sort_directories(entries: &[Entry], directories: &mut [usize]) {
    directories.sort_by(|&left, &right| {
        let left = &entries[left];
        let right = &entries[right];
        left.path
            .split('/')
            .count()
            .cmp(&right.path.split('/').count())
            .then_with(|| left.path.cmp(&right.path))
    });
}

fn planned_entries(indices: Vec<usize>, kind: PlannedKind) -> impl Iterator<Item = PlannedEntry> {
    indices
        .into_iter()
        .map(move |index| PlannedEntry { index, kind })
}

fn planned_hardlinks(hardlinks: &[(usize, usize)]) -> impl Iterator<Item = PlannedEntry> + '_ {
    hardlinks
        .iter()
        .copied()
        .map(|(index, target)| PlannedEntry {
            index,
            kind: PlannedKind::Hardlink { target },
        })
}
