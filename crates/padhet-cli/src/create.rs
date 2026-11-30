//! Creates archives from filesystem paths.
//!
//! The archive is written to a temporary file beside the destination, synced,
//! and renamed into place. An existing archive is replaced only after the new
//! one is complete.

use std::collections::HashMap;
use std::fs::{self, File, Metadata as FsMetadata};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use padhet_core::Codec;
use padhet_core::format::{WriteError, WriteOptions, Writer};

use crate::cli::{CreateArgs, Mode};
use crate::error::CliError;
use collect::{Entry, timestamp_ms};

mod collect;

const TEMP_PREFIX: &str = ".pdh-tmp-";
const TEMP_ATTEMPTS: u8 = 16;

pub fn run(args: CreateArgs) -> Result<(), CliError> {
    let codec = codec(args.mode)?;
    let block_size = args.block_size;
    let cwd = std::env::current_dir()?;
    let archive_path = absolute_archive(&args.archive)?;
    check_destination(&args.archive, args.force)?;
    let entries = collect::collect(&args.paths, &cwd, Some(&archive_path))?;
    publish(&args.archive, args.force, |file| {
        let options = write_options(block_size, codec)?;
        write_archive(file, &entries, options)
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

fn absolute_archive(archive: &Path) -> Result<PathBuf, CliError> {
    if archive.file_name().is_none() {
        return Err(CliError::General("archive path must name a file".into()));
    }
    // Stay lexical: canonicalize returns a \\?\ path on Windows that never
    // matches a path produced by read_dir.
    Ok(std::path::absolute(archive)?)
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

fn write_options(block_size: u32, codec: Codec) -> Result<WriteOptions, CliError> {
    Ok(WriteOptions {
        archive_id: archive_id()?,
        created_unix_ms: timestamp_ms(SystemTime::now())?,
        block_size,
        codec,
    })
}

fn write_archive(
    file: &mut File,
    entries: &[Entry],
    options: WriteOptions,
) -> Result<(), CliError> {
    let mut writer = Writer::new(file, options).map_err(write_error)?;
    let mut links = HashMap::new();
    for entry in entries {
        write_entry(&mut writer, entry, &mut links)?;
    }
    writer.finish().map_err(write_error)?;
    Ok(())
}

fn write_entry<W: Write>(
    writer: &mut Writer<W>,
    entry: &Entry,
    links: &mut HashMap<FileKey, String>,
) -> Result<(), CliError> {
    if let Some(target) = &entry.symlink {
        writer
            .add_symlink(&entry.path, target, entry.metadata)
            .map_err(write_error)
    } else if entry.is_dir {
        writer
            .add_directory_with_metadata(&entry.path, entry.metadata)
            .map_err(write_error)
    } else {
        write_file(writer, entry, links)
    }
}

fn write_file<W: Write>(
    writer: &mut Writer<W>,
    entry: &Entry,
    links: &mut HashMap<FileKey, String>,
) -> Result<(), CliError> {
    let mut file = File::open(&entry.source)?;
    let metadata = file.metadata()?;
    let portable = collect::portable_metadata(&metadata)?;
    let key = file_key(&entry.source, &metadata)?;
    if let Some(target) = key.and_then(|key| links.get(&key).cloned()) {
        // The first path carries the data; later links point back to it.
        return writer
            .add_hardlink(&entry.path, &target, portable)
            .map_err(write_error);
    }
    if let Some(key) = key {
        links.insert(key, entry.path.clone());
    }
    writer
        .add_file_from_reader_with_metadata(&entry.path, metadata.len(), &mut file, portable)
        .map_err(write_error)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FileKey {
    volume: u64,
    index: u64,
}

#[cfg(unix)]
fn file_key(_path: &Path, metadata: &FsMetadata) -> io::Result<Option<FileKey>> {
    use std::os::unix::fs::MetadataExt;
    Ok((metadata.nlink() > 1).then_some(FileKey {
        volume: metadata.dev(),
        index: metadata.ino(),
    }))
}

#[cfg(windows)]
fn file_key(path: &Path, _metadata: &FsMetadata) -> io::Result<Option<FileKey>> {
    let handle = winapi_util::Handle::from_path_any(path)?;
    let info = winapi_util::file::information(&handle)?;
    Ok((info.number_of_links() > 1).then_some(FileKey {
        volume: info.volume_serial_number(),
        index: info.file_index(),
    }))
}

fn archive_id() -> Result<[u8; 16], CliError> {
    let mut id = [0; 16];
    getrandom::fill(&mut id).map_err(random_error)?;
    // Set the UUIDv4 version and variant bits.
    id[6] = (id[6] & 0x0f) | 0x40;
    id[8] = (id[8] & 0x3f) | 0x80;
    Ok(id)
}

fn random_u64() -> Result<u64, CliError> {
    getrandom::u64().map_err(random_error)
}

fn random_error(error: getrandom::Error) -> CliError {
    CliError::Io(io::Error::other(error.to_string()))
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
    // Keep the temporary file beside the destination so rename stays on one filesystem.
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
    sync_parent(parent)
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

#[cfg(unix)]
fn sync_parent(parent: &Path) -> Result<(), CliError> {
    File::open(parent)?.sync_all()?;
    Ok(())
}

#[cfg(not(unix))]
fn sync_parent(_parent: &Path) -> Result<(), CliError> {
    // std has no directory fsync on Windows, so durability stops at the file.
    Ok(())
}

#[cfg(test)]
mod tests;
