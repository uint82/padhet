use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use tempfile::tempdir;

use super::collect::{self, absolute_input, archive_root, child_stored, stored_path};
use super::*;

#[test]
fn absolute_input_removes_current_directory_components() {
    let cwd = std::env::temp_dir();
    let path = absolute_input(Path::new("./a/./b"), &cwd).unwrap();

    assert_eq!(path, cwd.join("a").join("b"));
}

#[test]
fn absolute_input_rejects_parent_components() {
    let cwd = std::env::temp_dir();

    assert!(absolute_input(Path::new("../escape"), &cwd).is_err());
}

#[test]
fn archive_root_uses_cwd_for_relative_inputs() {
    let dir = tempdir().unwrap();
    let inputs = [dir.path().join("a"), dir.path().join("b")];
    let root = archive_root(dir.path(), &inputs, true).unwrap();

    assert_eq!(root, dir.path());
}

#[test]
fn archive_root_uses_common_parent_for_absolute_inputs() {
    let dir = tempdir().unwrap();
    let inputs = [
        dir.path().join("a").join("one.txt"),
        dir.path().join("b").join("two.txt"),
    ];
    let root = archive_root(dir.path(), &inputs, false).unwrap();

    assert_eq!(root, dir.path());
}

#[test]
fn stored_path_joins_components_with_slashes() {
    let dir = tempdir().unwrap();
    let absolute = dir.path().join("a").join("b.txt");

    assert_eq!(stored_path(dir.path(), &absolute).unwrap(), "a/b.txt");
}

#[test]
fn child_stored_normalizes_names_to_nfc() {
    let path = child_stored("dir", OsStr::new("cafe\u{301}")).unwrap();

    assert_eq!(path, "dir/caf\u{e9}");
}

#[test]
fn codec_maps_each_supported_mode() {
    assert_eq!(codec(Mode::Store).unwrap(), Codec::Store);
    assert_eq!(codec(Mode::Fast).unwrap(), Codec::Fast);
    assert_eq!(codec(Mode::Balanced).unwrap(), Codec::Balanced);
}

#[test]
fn timestamp_ms_handles_times_before_the_epoch() {
    let before = UNIX_EPOCH - Duration::from_millis(1500);

    assert_eq!(timestamp_ms(before).unwrap(), -1500);
}

#[test]
fn archive_id_sets_uuid_version_and_variant() {
    let id = archive_id().unwrap();

    assert_eq!(id[6] & 0xf0, 0x40);
    assert_eq!(id[8] & 0xc0, 0x80);
}

#[test]
fn check_destination_refuses_existing_paths_without_force() {
    let dir = tempdir().unwrap();
    let archive = dir.path().join("out.pdh");
    fs::write(&archive, b"old").unwrap();

    assert!(check_destination(&archive, false).is_err());
    assert!(check_destination(&archive, true).is_ok());
}

#[test]
fn collect_sorts_entries_by_stored_path() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("a.txt");
    let nested = dir.path().join("z");
    fs::write(&file, b"a").unwrap();
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("b.txt"), b"b").unwrap();

    let entries = collect::collect(&[nested, file], dir.path(), None).unwrap();
    let paths = entries
        .iter()
        .map(|entry| entry.path.as_str())
        .collect::<Vec<_>>();

    assert_eq!(paths, ["a.txt", "z", "z/b.txt"]);
    assert!(!entries[0].is_dir);
    assert!(entries[1].is_dir);
}

#[test]
fn collect_skips_the_archive_itself() {
    let dir = tempdir().unwrap();
    let archive = dir.path().join("out.pdh");
    let keep = dir.path().join("keep.txt");
    fs::write(&archive, b"old").unwrap();
    fs::write(&keep, b"keep").unwrap();

    let entries = collect::collect(&[archive.clone(), keep], dir.path(), Some(&archive)).unwrap();

    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "keep.txt");
}

#[test]
fn collect_skips_a_repeated_input() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("a.txt");
    fs::write(&file, b"a").unwrap();

    let entries = collect::collect(&[file.clone(), file], dir.path(), None).unwrap();

    assert_eq!(entries.len(), 1);
}

#[test]
fn publish_replaces_the_archive_only_after_writing() {
    let dir = tempdir().unwrap();
    let archive = dir.path().join("out.pdh");

    publish(&archive, false, |file| {
        file.write_all(b"data")?;
        Ok(())
    })
    .unwrap();

    assert_eq!(fs::read(&archive).unwrap(), b"data");
}

#[test]
fn publish_removes_the_temporary_file_after_a_write_error() {
    let dir = tempdir().unwrap();
    let archive = dir.path().join("out.pdh");

    let result = publish(&archive, false, |_file| {
        Err(CliError::General("write failed".into()))
    });

    assert!(result.is_err());
    assert!(!archive.exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn publish_does_not_replace_an_archive_created_after_the_check() {
    let dir = tempdir().unwrap();
    let archive = dir.path().join("out.pdh");

    let result = publish(&archive, false, |_file| {
        fs::write(&archive, b"other").unwrap();
        Ok(())
    });

    assert!(result.is_err());
    assert_eq!(fs::read(&archive).unwrap(), b"other");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}
