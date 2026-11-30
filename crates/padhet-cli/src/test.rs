//! Archive integrity check.
//!
//! Opening the reader verifies the header, footer, and index. Every file entry
//! is then decoded so its block CRCs are checked too. Links and directories
//! carry no data blocks, so they are skipped.

use std::fs::File;
use std::io::{Read, Seek};

use padhet_core::format::{EntryType, RandomAccessReader, ReadError, ReadLimits};

use crate::cli::ArchiveArgs;
use crate::error::CliError;

#[cfg(test)]
mod tests;

// Verification is not extraction. A megabyte of zeros already expands past
// the default 1000:1 limit, and it is not a bomb, just boring data.
const NO_LIMITS: ReadLimits = ReadLimits {
    max_entry_size: None,
    max_ratio: None,
};

/// Verifies every entry in the archive.
pub fn run(args: ArchiveArgs) -> Result<(), CliError> {
    let file = File::open(&args.archive)?;
    let mut reader = RandomAccessReader::with_limits(file, NO_LIMITS)?;
    verify_entries(&mut reader)
}

fn verify_entries<R: Read + Seek>(reader: &mut RandomAccessReader<R>) -> Result<(), CliError> {
    for index in 0..reader.entries().len() {
        verify_entry(reader, index)?;
    }
    Ok(())
}

fn verify_entry<R: Read + Seek>(
    reader: &mut RandomAccessReader<R>,
    index: usize,
) -> Result<(), CliError> {
    if reader.entries()[index].entry_type != EntryType::File {
        return Ok(());
    }
    if let Err(error) = reader.read_entry(index) {
        let path = reader.entries()[index].path.clone();
        return Err(entry_failure(path, error));
    }
    Ok(())
}

fn entry_failure(path: String, error: ReadError) -> CliError {
    CliError::Entry {
        path,
        cause: Box::new(error.into()),
    }
}
