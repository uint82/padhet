use std::io::{Read, Seek};

use crate::extract::{ExtractError, ExtractPlan, PlannedKind};
use crate::format::{EntryType, RandomAccessReader};

pub(super) fn check_reader<R: Read + Seek>(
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
