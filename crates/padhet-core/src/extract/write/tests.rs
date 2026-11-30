use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(unix)]
use std::time::UNIX_EPOCH;

use crate::Codec;
use crate::extract::{ExtractError, ExtractOptions, ExtractPlan, ExtractWriteOptions};
use crate::format::{Metadata, RandomAccessReader, WriteOptions, Writer};
use crate::safety::Platform;

use super::temp::TEMP_PREFIX;

mod links;
mod options;

const ARCHIVE_ID: [u8; 16] = [0x44; 16];
const BLOCK_SIZE: u32 = 1024;
static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new() -> Self {
        loop {
            let counter = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("padhet-extract-{}-{counter}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => {
                    let path = fs::canonicalize(&path).expect("canonical temp dir");
                    return Self { path };
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("create temp dir: {error}"),
            }
        }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn archive(add: impl FnOnce(&mut Writer<Vec<u8>>)) -> Vec<u8> {
    let options = WriteOptions {
        archive_id: ARCHIVE_ID,
        created_unix_ms: 0,
        block_size: BLOCK_SIZE,
        codec: Codec::Store,
    };
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    add(&mut writer);
    writer.finish().expect("finish")
}

fn build_plan(bytes: &[u8], root: &Path) -> ExtractPlan {
    let mut reader = RandomAccessReader::new(Cursor::new(bytes)).expect("reader");
    let mut options = ExtractOptions::new(root);
    options.max_entries = None;
    options.max_total_size = None;
    options.read_limits.max_entry_size = None;
    options.read_limits.max_ratio = None;
    options.platform = Platform::Unix;
    options.case_insensitive = false;
    ExtractPlan::build(&mut reader, &options).expect("plan")
}

fn extract(bytes: &[u8], root: &Path) -> Result<(), ExtractError> {
    let mut reader = RandomAccessReader::new(Cursor::new(bytes)).expect("reader");
    let plan = build_plan(bytes, root);
    plan.extract(&mut reader)
}

fn extract_with(
    bytes: &[u8],
    root: &Path,
    options: ExtractWriteOptions,
) -> Result<Vec<PathBuf>, ExtractError> {
    let mut reader = RandomAccessReader::new(Cursor::new(bytes)).expect("reader");
    let plan = build_plan(bytes, root);
    plan.extract_with(&mut reader, &options)
}

fn assert_no_temp_files(root: &Path) {
    for entry in fs::read_dir(root).expect("read root") {
        let name = entry.expect("entry").file_name();
        assert!(
            !name.to_string_lossy().starts_with(TEMP_PREFIX),
            "temporary file left behind: {}",
            name.to_string_lossy()
        );
    }
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).expect("metadata").permissions().mode() & 0o7777
}

#[cfg(unix)]
fn mtime_ms(path: &Path) -> i64 {
    let duration = fs::metadata(path)
        .expect("metadata")
        .modified()
        .expect("modified")
        .duration_since(UNIX_EPOCH)
        .expect("time");
    i64::try_from(duration.as_millis()).expect("milliseconds")
}

#[test]
fn writes_directories_files_and_metadata() {
    let root = TempDir::new();
    let mtime = 1_600_000_000_123;
    let bytes = archive(|writer| {
        writer
            .add_directory_with_metadata(
                "dir",
                Metadata {
                    mode: 0o6750,
                    mtime_ms: mtime,
                    ..Metadata::default()
                },
            )
            .expect("directory");
        writer
            .add_file_with_metadata(
                "dir/file",
                b"data",
                Metadata {
                    mode: 0o7755,
                    mtime_ms: mtime,
                    ..Metadata::default()
                },
            )
            .expect("file");
    });

    extract(&bytes, root.path()).expect("extract");

    assert_eq!(
        fs::read(root.path().join("dir/file")).expect("file"),
        b"data"
    );
    #[cfg(unix)]
    {
        assert_eq!(mode(&root.path().join("dir")), 0o750);
        assert_eq!(mode(&root.path().join("dir/file")), 0o1755);
        assert_eq!(mtime_ms(&root.path().join("dir")) / 1000, mtime / 1000);
        assert_eq!(mtime_ms(&root.path().join("dir/file")) / 1000, mtime / 1000);
    }
}

#[test]
fn creates_implicit_parent_directories() {
    let root = TempDir::new();
    let bytes = archive(|writer| {
        writer.add_file("a/b/c", b"data").expect("file");
    });

    extract(&bytes, root.path()).expect("extract");

    assert_eq!(fs::read(root.path().join("a/b/c")).expect("file"), b"data");
    assert!(root.path().join("a/b").is_dir());
}

#[test]
fn refuses_to_replace_an_existing_file() {
    let root = TempDir::new();
    fs::write(root.path().join("file"), b"old").expect("existing file");
    let bytes = archive(|writer| {
        writer.add_file("file", b"new").expect("file");
    });

    let error = extract(&bytes, root.path()).expect_err("error");

    assert!(matches!(error, ExtractError::Exists(path) if path.ends_with("file")));
    assert_eq!(fs::read(root.path().join("file")).expect("file"), b"old");
    assert_no_temp_files(root.path());
}

#[test]
fn cleans_up_after_a_later_failure() {
    let root = TempDir::new();
    fs::write(root.path().join("blocked"), b"keep").expect("blocked file");
    let bytes = archive(|writer| {
        writer.add_file("a/file", b"data").expect("file");
        writer.add_file("blocked", b"new").expect("blocked");
    });

    let error = extract(&bytes, root.path()).expect_err("error");

    assert!(matches!(error, ExtractError::Exists(path) if path.ends_with("blocked")));
    assert!(!root.path().join("a").exists());
    assert_eq!(
        fs::read(root.path().join("blocked")).expect("blocked"),
        b"keep"
    );
    assert_no_temp_files(root.path());
}

#[cfg(unix)]
#[test]
fn keeps_metadata_of_an_existing_directory() {
    use std::os::unix::fs::PermissionsExt;

    let root = TempDir::new();
    let existing = root.path().join("dir");
    fs::create_dir(&existing).expect("directory");
    fs::set_permissions(&existing, fs::Permissions::from_mode(0o700)).expect("mode");
    let bytes = archive(|writer| {
        writer
            .add_directory_with_metadata(
                "dir",
                Metadata {
                    mode: 0o755,
                    ..Metadata::default()
                },
            )
            .expect("directory");
        writer.add_file("dir/file", b"data").expect("file");
    });

    extract(&bytes, root.path()).expect("extract");

    assert_eq!(mode(&existing), 0o700);
    assert_eq!(fs::read(existing.join("file")).expect("file"), b"data");
}

#[cfg(unix)]
#[test]
fn applies_restrictive_directory_metadata_after_children() {
    use std::os::unix::fs::PermissionsExt;

    let root = TempDir::new();
    let bytes = archive(|writer| {
        writer
            .add_directory_with_metadata(
                "a",
                Metadata {
                    mode: 0o400,
                    ..Metadata::default()
                },
            )
            .expect("parent");
        writer
            .add_directory_with_metadata(
                "a/b",
                Metadata {
                    mode: 0o700,
                    ..Metadata::default()
                },
            )
            .expect("child");
        writer.add_file("a/b/file", b"data").expect("file");
    });

    extract(&bytes, root.path()).expect("extract");

    let parent = root.path().join("a");
    assert_eq!(mode(&parent), 0o400);
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o700)).expect("mode");
    assert_eq!(fs::read(parent.join("b/file")).expect("file"), b"data");
}

#[test]
fn rejects_a_plan_for_a_different_archive() {
    let root = TempDir::new();
    let planned = archive(|writer| {
        writer.add_file("one", b"one").expect("file");
    });
    let other = archive(|writer| {
        writer.add_file("two", b"two").expect("file");
    });
    let plan = build_plan(&planned, root.path());
    let mut reader = RandomAccessReader::new(Cursor::new(other.as_slice())).expect("reader");

    let error = plan.extract(&mut reader).expect_err("error");

    assert!(matches!(error, ExtractError::Mismatch));
    assert!(fs::read_dir(root.path()).expect("root").next().is_none());
}
