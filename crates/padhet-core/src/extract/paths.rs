use std::collections::HashMap;

use crate::format::{Entry, EntryType};

use super::PlanError;

pub(super) struct PathIndex {
    case_insensitive: bool,
    paths: HashMap<String, usize>,
    exact: HashMap<String, usize>,
    required: HashMap<String, usize>,
}

impl PathIndex {
    pub(super) fn new(case_insensitive: bool, capacity: usize) -> Self {
        Self {
            case_insensitive,
            paths: HashMap::with_capacity(capacity),
            exact: HashMap::with_capacity(capacity),
            required: HashMap::new(),
        }
    }

    pub(super) fn insert(&mut self, entries: &[Entry], index: usize) -> Result<(), PlanError> {
        let entry = &entries[index];
        let key = self.key(&entry.path);
        if self.paths.contains_key(&key) {
            return Err(PlanError::DuplicatePath(entry.path.clone()));
        }
        if entry.entry_type != EntryType::Directory {
            if let Some(&other) = self.required.get(&key) {
                return Err(conflict(entries, index, other));
            }
        }
        for ancestor in ancestors(&key) {
            if let Some(&other) = self.paths.get(ancestor) {
                if entries[other].entry_type != EntryType::Directory {
                    return Err(conflict(entries, index, other));
                }
            }
            self.required.entry(ancestor.to_owned()).or_insert(index);
        }
        self.exact.insert(entry.path.clone(), index);
        self.paths.insert(key, index);
        Ok(())
    }

    pub(super) fn find(&self, path: &str) -> Option<usize> {
        self.exact.get(path).copied()
    }

    fn key(&self, path: &str) -> String {
        if self.case_insensitive {
            path.to_lowercase()
        } else {
            path.to_owned()
        }
    }
}

fn conflict(entries: &[Entry], index: usize, other: usize) -> PlanError {
    PlanError::PathConflict {
        path: entries[index].path.clone(),
        other: entries[other].path.clone(),
    }
}

fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(offset, _)| &path[..offset])
}
