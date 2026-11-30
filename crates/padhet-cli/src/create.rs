//! Creates archives from filesystem paths.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use padhet_core::Codec;
use padhet_core::format::{DEFAULT_BLOCK_SIZE, WriteError, WriteOptions, Writer};

use crate::cli::{CreateArgs, Mode};
use crate::error::CliError;
use collect::{Entry, timestamp_ms};

mod collect;

const TEMP_PREFIX: &str = ".pdh-tmp-";
const TEMP_ATTEMPTS: u8 = 16;

pub fn run(args: CreateArgs) -> Result<(), CliError> {
    let codec = codec(args.mode)?;
    let cwd = std::env::current_dir()?;
    check_destination(&args.archive, args.force)?;
    let entries = collect::collect(&args.paths, &cwd)?;
    publish(&args.archive, args.force, |file| {
        write_archive(file, &entries, codec)
    })
}

fn codec(mode: Mode) -> Result<Codec, CliError> {
    match mode {
        Mode::Store => Ok(Codec::Store),
        Mode::Fast => Ok(Codec::Fast),
        Mode::Balanced => Ok(Codec::Balanced),
        Mode::Max => Err(CliError::Unsupported(
            "max mode is not implemented yet".into(),
        )),
    }
}

fn check_destination(archive: &Path, force: bool) -> Result<(), CliError> {
    match archive.symlink_metadata() {
        Ok(metadata) if metadata.is_dir() => Err(CliError::General(format!(
            "archive path is a directory: {}",
            archive.display()
        ))),
        Ok(_) if !force => Err(CliError::General(format!(
            "archive already exists: {} (pass --force to replace it)",
            archive.display()
        ))),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn write_archive(file: &mut File, entries: &[Entry], codec: Codec) -> Result<(), CliError> {
    let options = WriteOptions {
        archive_id: archive_id()?,
        created_unix_ms: timestamp_ms(SystemTime::now())?,
        block_size: DEFAULT_BLOCK_SIZE,
        codec,
    };
    let mut writer = Writer::new(file, options).map_err(write_error)?;
    for entry in entries {
        write_entry(&mut writer, entry)?;
    }
    writer.finish().map_err(write_error)?;
    Ok(())
}

fn write_entry<W: Write>(writer: &mut Writer<W>, entry: &Entry) -> Result<(), CliError> {
    if entry.is_dir {
        writer
            .add_directory_with_metadata(&entry.path, entry.metadata)
            .map_err(write_error)
    } else {
        write_file(writer, entry)
    }
}

fn write_file<W: Write>(writer: &mut Writer<W>, entry: &Entry) -> Result<(), CliError> {
    let mut file = File::open(&entry.source)?;
    let metadata = file.metadata()?;
    let portable = collect::portable_metadata(&metadata)?;
    writer
        .add_file_from_reader_with_metadata(&entry.path, metadata.len(), &mut file, portable)
        .map_err(write_error)
}

fn archive_id() -> Result<[u8; 16], CliError> {
    let mut id = [0; 16];
    id[..8].copy_from_slice(&random_u64()?.to_le_bytes());
    id[8..].copy_from_slice(&random_u64()?.to_le_bytes());
    id[6] = (id[6] & 0x0f) | 0x40;
    id[8] = (id[8] & 0x3f) | 0x80;
    Ok(id)
}

fn random_u64() -> Result<u64, CliError> {
    getrandom::u64().map_err(|error| CliError::Io(io::Error::other(error.to_string())))
}

fn write_error(error: WriteError) -> CliError {
    match error {
        WriteError::Io(error) => CliError::Io(error),
        WriteError::TooLarge(what) => {
            CliError::SafetyLimit(format!("{what} exceeds the format limit"))
        }
        other => CliError::General(other.to_string()),
    }
}

fn publish(
    archive: &Path,
    force: bool,
    write: impl FnOnce(&mut File) -> Result<(), CliError>,
) -> Result<(), CliError> {
    let parent = archive
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (temp_path, mut file) = create_temp(parent)?;
    let result = write(&mut file).and_then(|()| file.sync_all().map_err(CliError::from));
    drop(file);
    if let Err(error) = result {
        remove_temp(&temp_path);
        return Err(error);
    }
    if !force {
        if let Err(error) = check_destination(archive, false) {
            remove_temp(&temp_path);
            return Err(error);
        }
    }
    if let Err(error) = fs::rename(&temp_path, archive) {
        remove_temp(&temp_path);
        return Err(error.into());
    }
    Ok(())
}

fn create_temp(parent: &Path) -> Result<(PathBuf, File), CliError> {
    for _ in 0..TEMP_ATTEMPTS {
        let name = format!("{TEMP_PREFIX}{:016x}", random_u64()?);
        let path = parent.join(name);
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(CliError::General(
        "could not create a temporary archive".into(),
    ))
}

fn remove_temp(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        eprintln!(
            "pdh: failed to remove temporary archive {}: {error}",
            path.display()
        );
    }
}

#[cfg(test)]
mod tests;
