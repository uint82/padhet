use std::io::Cursor;
use std::path::PathBuf;

use crate::Codec;
use crate::format::{EntryType, Metadata, RandomAccessReader, WriteOptions, Writer};
use crate::safety::{PathError, Platform};

use super::*;

const ARCHIVE_ID: [u8; 16] = [0x5a; 16];
const BLOCK_SIZE: u32 = 1024;
const FOOTER_LEN: usize = 40;
const INDEX_HEADER_LEN: usize = 32;
const ENTRY_TYPE_OFFSET: usize = 4;
const ENTRY_TYPE_FIFO: u8 = 4;
const ENTRY_TYPE_SOCKET: u8 = 5;
const ENTRY_TYPE_BLOCK_DEVICE: u8 = 6;
const ENTRY_TYPE_CHAR_DEVICE: u8 = 7;

fn archive(codec: Codec, add: impl FnOnce(&mut Writer<Vec<u8>>)) -> Vec<u8> {
    let options = WriteOptions {
        archive_id: ARCHIVE_ID,
        created_unix_ms: 0,
        block_size: BLOCK_SIZE,
        codec,
    };
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    add(&mut writer);
    writer.finish().expect("finish")
}

fn stored_archive(add: impl FnOnce(&mut Writer<Vec<u8>>)) -> Vec<u8> {
    archive(Codec::Store, add)
}

fn reader(bytes: &[u8]) -> RandomAccessReader<Cursor<&[u8]>> {
    RandomAccessReader::new(Cursor::new(bytes)).expect("reader")
}

fn root() -> PathBuf {
    std::env::temp_dir()
}

fn options() -> ExtractOptions {
    let mut options = ExtractOptions::new(root());
    options.max_entries = None;
    options.max_total_size = None;
    options.read_limits.max_entry_size = None;
    options.read_limits.max_ratio = None;
    options.platform = Platform::Unix;
    options.case_insensitive = false;
    options
}

fn plan(bytes: &[u8], options: &ExtractOptions) -> Result<ExtractPlan, PlanError> {
    let mut reader = reader(bytes);
    ExtractPlan::build(&mut reader, options)
}

fn plan_error(bytes: &[u8], options: &ExtractOptions) -> PlanError {
    plan(bytes, options).expect_err("plan should fail")
}

fn canonical_root() -> PathBuf {
    std::fs::canonicalize(root()).expect("canonical root")
}

fn set_entry_type(bytes: &mut [u8], entry_type: u8) {
    let footer = bytes.len() - FOOTER_LEN;
    let index_offset =
        u64::from_le_bytes(bytes[footer..footer + 8].try_into().expect("index offset")) as usize;
    let index_len = u64::from_le_bytes(
        bytes[footer + 8..footer + 16]
            .try_into()
            .expect("index length"),
    ) as usize;
    bytes[index_offset + INDEX_HEADER_LEN + ENTRY_TYPE_OFFSET] = entry_type;
    let index_crc = crate::format::crc32c_checksum(&bytes[index_offset..index_offset + index_len]);
    bytes[footer + 24..footer + 28].copy_from_slice(&index_crc.to_le_bytes());
    let footer_crc = crate::format::crc32c_checksum(&bytes[footer..footer + 28]);
    bytes[footer + 28..footer + 32].copy_from_slice(&footer_crc.to_le_bytes());
}

#[test]
fn defaults_bound_entries_total_size_and_ratio() {
    let options = ExtractOptions::new(root());

    assert_eq!(options.max_entries, Some(DEFAULT_MAX_ENTRIES));
    assert_eq!(options.max_total_size, Some(DEFAULT_MAX_TOTAL_SIZE));
    assert_eq!(options.read_limits.max_entry_size, None);
    assert_eq!(options.read_limits.max_ratio, Some(1000));
}

#[test]
fn resolves_the_extraction_root() {
    let bytes = stored_archive(|writer| {
        writer.add_file("file", b"data").expect("file");
    });
    let options = ExtractOptions::new(root().join("."));
    let plan = plan(&bytes, &options).expect("plan");

    assert_eq!(plan.root(), canonical_root().as_path());
}

#[test]
fn rejects_a_missing_extraction_root() {
    let bytes = stored_archive(|writer| {
        writer.add_file("file", b"data").expect("file");
    });
    let missing = root().join(format!("padhet-missing-root-{}", std::process::id()));
    let mut options = options();
    options.root = missing.clone();
    let error = plan_error(&bytes, &options);

    assert!(matches!(error, PlanError::Root { path, .. } if path == missing));
}

#[test]
fn rejects_an_extraction_root_that_is_a_file() {
    let bytes = stored_archive(|writer| {
        writer.add_file("file", b"data").expect("file");
    });
    let mut options = options();
    options.root = std::env::current_exe().expect("current executable");
    let error = plan_error(&bytes, &options);

    assert!(matches!(error, PlanError::RootNotDirectory(_)));
}

#[test]
fn plans_an_empty_archive() {
    let bytes = stored_archive(|_| {});
    let plan = plan(&bytes, &options()).expect("plan");

    assert!(plan.entries().is_empty());
    assert_eq!(plan.total_size(), 0);
}

#[test]
fn rejects_a_parent_path() {
    let bytes = stored_archive(|writer| {
        writer.add_file("../escape", b"data").expect("file");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::Path {
            cause: PathError::ParentComponent,
            ..
        }
    ));
}

#[test]
fn rejects_an_absolute_path() {
    let bytes = stored_archive(|writer| {
        writer.add_file("/escape", b"data").expect("file");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::Path {
            cause: PathError::Absolute,
            ..
        }
    ));
}

#[test]
fn rejects_a_windows_reserved_path() {
    let bytes = stored_archive(|writer| {
        writer.add_file("CON", b"data").expect("file");
    });
    let mut options = options();
    options.platform = Platform::Windows;
    let error = plan_error(&bytes, &options);

    assert!(matches!(
        error,
        PlanError::Path {
            cause: PathError::WindowsReserved,
            ..
        }
    ));
}

#[test]
fn rejects_a_symlink_that_escapes_the_root() {
    let bytes = stored_archive(|writer| {
        writer
            .add_symlink("dir/link", "../../escape", Metadata::default())
            .expect("symlink");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::Link {
            cause: PathError::EscapesRoot,
            ..
        }
    ));
}

#[test]
fn rejects_an_absolute_symlink_target() {
    let bytes = stored_archive(|writer| {
        writer
            .add_symlink("link", "/etc/passwd", Metadata::default())
            .expect("symlink");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::Link {
            cause: PathError::Absolute,
            ..
        }
    ));
}

#[test]
fn accepts_a_symlink_inside_the_root() {
    let bytes = stored_archive(|writer| {
        writer.add_directory("dir").expect("directory");
        writer
            .add_symlink("dir/link", "../target", Metadata::default())
            .expect("symlink");
    });
    let plan = plan(&bytes, &options()).expect("plan");

    assert_eq!(plan.entries().len(), 2);
    assert_eq!(plan.entries()[1].kind, PlannedKind::Symlink);
}

#[test]
fn plans_a_hardlink_to_a_file() {
    let bytes = stored_archive(|writer| {
        writer.add_file("target", b"data").expect("file");
        writer
            .add_hardlink("link", "target", Metadata::default())
            .expect("hardlink");
    });
    let plan = plan(&bytes, &options()).expect("plan");

    assert_eq!(
        plan.entries()[0],
        PlannedEntry {
            index: 0,
            kind: PlannedKind::File,
        }
    );
    assert_eq!(
        plan.entries()[1],
        PlannedEntry {
            index: 1,
            kind: PlannedKind::Hardlink { target: 0 },
        }
    );
}

#[test]
fn orders_a_hardlink_after_its_target() {
    let bytes = stored_archive(|writer| {
        writer
            .add_hardlink("link", "target", Metadata::default())
            .expect("hardlink");
        writer.add_file("target", b"data").expect("file");
    });
    let plan = plan(&bytes, &options()).expect("plan");

    assert_eq!(
        plan.entries()[0],
        PlannedEntry {
            index: 1,
            kind: PlannedKind::File,
        }
    );
    assert_eq!(
        plan.entries()[1],
        PlannedEntry {
            index: 0,
            kind: PlannedKind::Hardlink { target: 1 },
        }
    );
}

#[test]
fn rejects_a_hardlink_to_a_missing_entry() {
    let bytes = stored_archive(|writer| {
        writer
            .add_hardlink("link", "missing", Metadata::default())
            .expect("hardlink");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(error, PlanError::HardlinkTargetMissing { .. }));
}

#[test]
fn rejects_a_hardlink_to_a_directory() {
    let bytes = stored_archive(|writer| {
        writer.add_directory("dir").expect("directory");
        writer
            .add_hardlink("link", "dir", Metadata::default())
            .expect("hardlink");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::HardlinkTargetNotFile {
            entry_type: EntryType::Directory,
            ..
        }
    ));
}

#[test]
fn rejects_a_hardlink_to_a_symlink() {
    let bytes = stored_archive(|writer| {
        writer
            .add_symlink("target", "elsewhere", Metadata::default())
            .expect("symlink");
        writer
            .add_hardlink("link", "target", Metadata::default())
            .expect("hardlink");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::HardlinkTargetNotFile {
            entry_type: EntryType::Symlink,
            ..
        }
    ));
}

#[test]
fn rejects_a_hardlink_with_an_unsafe_target() {
    let bytes = stored_archive(|writer| {
        writer.add_file("target", b"data").expect("file");
        writer
            .add_hardlink("link", "../target", Metadata::default())
            .expect("hardlink");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::Link {
            cause: PathError::ParentComponent,
            ..
        }
    ));
}

#[test]
fn rejects_a_hardlink_target_with_the_wrong_case() {
    let bytes = stored_archive(|writer| {
        writer.add_file("Target", b"data").expect("file");
        writer
            .add_hardlink("link", "target", Metadata::default())
            .expect("hardlink");
    });
    let mut options = options();
    options.case_insensitive = true;
    let error = plan_error(&bytes, &options);

    assert!(matches!(error, PlanError::HardlinkTargetMissing { .. }));
}

#[test]
fn rejects_device_fifo_and_socket_entries() {
    for (entry_type, expected) in [
        (ENTRY_TYPE_FIFO, EntryType::Fifo),
        (ENTRY_TYPE_SOCKET, EntryType::Socket),
        (ENTRY_TYPE_BLOCK_DEVICE, EntryType::BlockDevice),
        (ENTRY_TYPE_CHAR_DEVICE, EntryType::CharDevice),
    ] {
        let mut bytes = stored_archive(|writer| {
            writer.add_file("node", b"").expect("file");
        });
        set_entry_type(&mut bytes, entry_type);
        let error = plan_error(&bytes, &options());

        assert!(matches!(
            error,
            PlanError::UnsupportedEntry {
                path,
                entry_type: kind,
            } if path == "node" && kind == expected
        ));
    }
}

#[test]
fn rejects_duplicate_paths() {
    let bytes = stored_archive(|writer| {
        writer.add_file("same", b"one").expect("first");
        writer.add_file("same", b"two").expect("second");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(error, PlanError::DuplicatePath(path) if path == "same"));
}

#[test]
fn rejects_a_file_that_is_a_parent_of_another_file() {
    let bytes = stored_archive(|writer| {
        writer.add_file("a", b"one").expect("parent");
        writer.add_file("a/b", b"two").expect("child");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::PathConflict { path, other } if path == "a/b" && other == "a"
    ));
}

#[test]
fn rejects_a_file_that_is_a_child_of_another_file() {
    let bytes = stored_archive(|writer| {
        writer.add_file("a/b", b"two").expect("child");
        writer.add_file("a", b"one").expect("parent");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::PathConflict { path, other } if path == "a" && other == "a/b"
    ));
}

#[test]
fn rejects_a_symlink_that_is_a_parent_of_a_file() {
    let bytes = stored_archive(|writer| {
        writer
            .add_symlink("a", "target", Metadata::default())
            .expect("symlink");
        writer.add_file("a/b", b"two").expect("file");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(
        error,
        PlanError::PathConflict { path, other } if path == "a/b" && other == "a"
    ));
}

#[test]
fn rejects_a_file_and_directory_with_the_same_path() {
    let bytes = stored_archive(|writer| {
        writer.add_file("a", b"one").expect("file");
        writer.add_directory("a").expect("directory");
    });
    let error = plan_error(&bytes, &options());

    assert!(matches!(error, PlanError::DuplicatePath(path) if path == "a"));
}

#[test]
fn allows_a_directory_that_is_a_parent_of_a_file() {
    let bytes = stored_archive(|writer| {
        writer.add_directory("a").expect("directory");
        writer.add_file("a/b", b"two").expect("file");
    });
    let plan = plan(&bytes, &options()).expect("plan");

    assert_eq!(plan.entries()[0].kind, PlannedKind::Directory);
    assert_eq!(plan.entries()[1].kind, PlannedKind::File);
}

#[test]
fn allows_a_directory_added_after_its_child() {
    let bytes = stored_archive(|writer| {
        writer.add_file("a/b", b"two").expect("file");
        writer.add_directory("a").expect("directory");
    });
    let plan = plan(&bytes, &options()).expect("plan");

    assert_eq!(plan.entries()[0].kind, PlannedKind::Directory);
    assert_eq!(plan.entries()[1].kind, PlannedKind::File);
}

#[test]
fn rejects_case_only_duplicates_when_enabled() {
    let bytes = stored_archive(|writer| {
        writer.add_file("A", b"one").expect("first");
        writer.add_file("a", b"two").expect("second");
    });
    let mut options = options();
    options.case_insensitive = true;
    let error = plan_error(&bytes, &options);

    assert!(matches!(error, PlanError::DuplicatePath(path) if path == "a"));
}

#[test]
fn allows_case_only_paths_when_disabled() {
    let bytes = stored_archive(|writer| {
        writer.add_file("A", b"one").expect("first");
        writer.add_file("a", b"two").expect("second");
    });
    let plan = plan(&bytes, &options()).expect("plan");

    assert_eq!(plan.entries().len(), 2);
}

#[test]
fn rejects_a_case_only_parent_conflict() {
    let bytes = stored_archive(|writer| {
        writer.add_file("A", b"one").expect("parent");
        writer.add_file("a/b", b"two").expect("child");
    });
    let mut options = options();
    options.case_insensitive = true;
    let error = plan_error(&bytes, &options);

    assert!(matches!(
        error,
        PlanError::PathConflict { path, other } if path == "a/b" && other == "A"
    ));
}

#[test]
fn orders_entries_for_writing() {
    let bytes = stored_archive(|writer| {
        writer
            .add_symlink("link", "z/file", Metadata::default())
            .expect("symlink");
        writer
            .add_hardlink("hard", "z/file", Metadata::default())
            .expect("hardlink");
        writer.add_file("z/file", b"data").expect("file");
        writer.add_directory("z").expect("directory");
        writer.add_directory("a/b").expect("directory");
        writer.add_directory("a").expect("directory");
    });
    let plan = plan(&bytes, &options()).expect("plan");
    let ordered: Vec<_> = plan
        .entries()
        .iter()
        .map(|entry| (entry.index, entry.kind))
        .collect();

    assert_eq!(
        ordered,
        vec![
            (5, PlannedKind::Directory),
            (3, PlannedKind::Directory),
            (4, PlannedKind::Directory),
            (2, PlannedKind::File),
            (1, PlannedKind::Hardlink { target: 2 }),
            (0, PlannedKind::Symlink),
        ]
    );
    assert_eq!(plan.total_size(), 4);
}

#[test]
fn rejects_too_many_entries() {
    let bytes = stored_archive(|writer| {
        writer.add_file("one", b"1").expect("first");
        writer.add_file("two", b"2").expect("second");
    });
    let mut options = options();
    options.max_entries = Some(1);
    let error = plan_error(&bytes, &options);

    assert!(matches!(error, PlanError::LimitExceeded("entry count")));
}

#[test]
fn allows_entries_at_the_count_limit() {
    let bytes = stored_archive(|writer| {
        writer.add_file("one", b"1").expect("first");
        writer.add_file("two", b"2").expect("second");
    });
    let mut options = options();
    options.max_entries = Some(2);

    assert!(plan(&bytes, &options).is_ok());
}

#[test]
fn rejects_total_size_over_the_limit() {
    let bytes = stored_archive(|writer| {
        writer.add_file("one", b"abc").expect("first");
        writer.add_file("two", b"de").expect("second");
    });
    let mut options = options();
    options.max_total_size = Some(4);
    let error = plan_error(&bytes, &options);

    assert!(matches!(error, PlanError::LimitExceeded("total size")));
}

#[test]
fn allows_total_size_at_the_limit() {
    let bytes = stored_archive(|writer| {
        writer.add_file("one", b"abc").expect("first");
        writer.add_file("two", b"de").expect("second");
    });
    let mut options = options();
    options.max_total_size = Some(5);
    let plan = plan(&bytes, &options).expect("plan");

    assert_eq!(plan.total_size(), 5);
}

#[test]
fn total_size_ignores_hardlinks() {
    let bytes = stored_archive(|writer| {
        writer.add_file("target", b"data").expect("file");
        writer
            .add_hardlink("link", "target", Metadata::default())
            .expect("hardlink");
    });
    let mut options = options();
    options.max_total_size = Some(4);
    let plan = plan(&bytes, &options).expect("plan");

    assert_eq!(plan.total_size(), 4);
}

#[test]
fn rejects_entry_size_over_the_limit() {
    let bytes = stored_archive(|writer| {
        writer.add_file("file", b"hello").expect("file");
    });
    let mut options = options();
    options.read_limits.max_entry_size = Some(4);
    let error = plan_error(&bytes, &options);

    assert!(matches!(error, PlanError::LimitExceeded("entry size")));
}

#[test]
fn allows_entry_size_at_the_limit() {
    let bytes = stored_archive(|writer| {
        writer.add_file("file", b"hello").expect("file");
    });
    let mut options = options();
    options.read_limits.max_entry_size = Some(5);

    assert!(plan(&bytes, &options).is_ok());
}

#[test]
fn rejects_expansion_ratio_over_the_limit() {
    let bytes = archive(Codec::Balanced, |writer| {
        writer.add_file("bomb", &[0; 4096]).expect("file");
    });
    let mut options = options();
    options.read_limits.max_ratio = Some(1);
    let error = plan_error(&bytes, &options);

    assert!(matches!(error, PlanError::LimitExceeded("expansion ratio")));
}

#[test]
fn allows_a_file_at_the_ratio_limit() {
    let bytes = stored_archive(|writer| {
        writer.add_file("file", b"data").expect("file");
    });
    let mut options = options();
    options.read_limits.max_ratio = Some(1);

    assert!(plan(&bytes, &options).is_ok());
}

#[test]
fn allows_an_empty_file_with_a_zero_ratio() {
    let bytes = stored_archive(|writer| {
        writer.add_file("empty", b"").expect("file");
    });
    let mut options = options();
    options.read_limits.max_ratio = Some(0);

    assert!(plan(&bytes, &options).is_ok());
}

#[test]
fn allows_a_bomb_when_the_ratio_limit_is_disabled() {
    let bytes = archive(Codec::Balanced, |writer| {
        writer.add_file("bomb", &[0; 4096]).expect("file");
    });
    let mut options = options();
    options.read_limits.max_ratio = None;

    assert!(plan(&bytes, &options).is_ok());
}
