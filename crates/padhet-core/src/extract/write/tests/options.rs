use std::fs;

use super::{TempDir, archive, assert_no_temp_files, build_plan, extract_with};
#[cfg(unix)]
use super::{mode, mtime_ms};
use crate::extract::{ExtractError, ExtractWriteOptions, Overwrite, Preserve};
#[cfg(unix)]
use crate::format::Metadata;

fn options(overwrite: Overwrite, preserve: Preserve) -> ExtractWriteOptions {
    ExtractWriteOptions {
        overwrite,
        preserve,
    }
}

#[test]
fn skips_existing_files_and_reports_them() {
    let root = TempDir::new();
    fs::write(root.path().join("file"), b"old").expect("existing file");
    let bytes = archive(|writer| {
        writer.add_file("file", b"new").expect("file");
        writer.add_file("other", b"data").expect("other");
    });

    let skipped = extract_with(&bytes, root.path(), options(Overwrite::Skip, Preserve::All))
        .expect("extract");

    assert_eq!(skipped, vec![root.path().join("file")]);
    assert_eq!(fs::read(root.path().join("file")).expect("file"), b"old");
    assert_eq!(fs::read(root.path().join("other")).expect("other"), b"data");
    assert_no_temp_files(root.path());
}

#[test]
fn replaces_existing_files() {
    let root = TempDir::new();
    fs::write(root.path().join("file"), b"old").expect("existing file");
    let bytes = archive(|writer| {
        writer.add_file("file", b"new").expect("file");
    });

    let skipped = extract_with(
        &bytes,
        root.path(),
        options(Overwrite::Replace, Preserve::All),
    )
    .expect("extract");

    assert!(skipped.is_empty());
    assert_eq!(fs::read(root.path().join("file")).expect("file"), b"new");
    assert_no_temp_files(root.path());
}

#[test]
fn refuses_to_replace_a_directory() {
    let root = TempDir::new();
    fs::create_dir(root.path().join("dir")).expect("directory");
    let bytes = archive(|writer| {
        writer.add_file("dir", b"data").expect("file");
    });

    let error = extract_with(
        &bytes,
        root.path(),
        options(Overwrite::Replace, Preserve::All),
    )
    .expect_err("error");

    assert!(matches!(error, ExtractError::Exists(path) if path.ends_with("dir")));
    assert!(root.path().join("dir").is_dir());
}

#[test]
fn reports_replaceable_destinations() {
    let root = TempDir::new();
    fs::write(root.path().join("file"), b"old").expect("existing file");
    fs::create_dir(root.path().join("dir")).expect("directory");
    let bytes = archive(|writer| {
        writer.add_file("file", b"new").expect("file");
        writer.add_file("missing", b"data").expect("missing");
        writer.add_directory("dir").expect("directory");
    });

    let plan = build_plan(&bytes, root.path());
    let destinations = plan.replaceable_destinations().expect("destinations");

    assert_eq!(destinations, vec![root.path().join("file")]);
}

#[cfg(unix)]
#[test]
fn replaces_a_symlink_without_touching_its_target() {
    let root = TempDir::new();
    let outside = TempDir::new();
    fs::write(outside.path().join("file"), b"safe").expect("outside file");
    std::os::unix::fs::symlink(outside.path().join("file"), root.path().join("link"))
        .expect("symlink");
    let bytes = archive(|writer| {
        writer.add_file("link", b"new").expect("file");
    });

    extract_with(
        &bytes,
        root.path(),
        options(Overwrite::Replace, Preserve::All),
    )
    .expect("extract");

    let metadata = fs::symlink_metadata(root.path().join("link")).expect("link");
    assert!(!metadata.file_type().is_symlink());
    assert_eq!(fs::read(root.path().join("link")).expect("link"), b"new");
    assert_eq!(
        fs::read(outside.path().join("file")).expect("outside file"),
        b"safe"
    );
}

#[cfg(unix)]
#[test]
fn replaces_a_file_with_a_symlink() {
    let root = TempDir::new();
    fs::write(root.path().join("link"), b"old").expect("existing file");
    let bytes = archive(|writer| {
        writer.add_file("target", b"data").expect("target");
        writer
            .add_symlink("link", "target", Metadata::default())
            .expect("symlink");
    });

    extract_with(
        &bytes,
        root.path(),
        options(Overwrite::Replace, Preserve::All),
    )
    .expect("extract");

    assert_eq!(
        fs::read_link(root.path().join("link")).expect("link"),
        std::path::Path::new("target")
    );
    assert_eq!(fs::read(root.path().join("link")).expect("target"), b"data");
}

#[cfg(unix)]
#[test]
fn preserves_mode_without_time_when_requested() {
    let root = TempDir::new();
    let mtime = 1_600_000_000_123;
    let bytes = archive(|writer| {
        writer
            .add_file_with_metadata(
                "file",
                b"data",
                Metadata {
                    mode: 0o751,
                    mtime_ms: mtime,
                    ..Metadata::default()
                },
            )
            .expect("file");
    });

    extract_with(
        &bytes,
        root.path(),
        options(Overwrite::Fail, Preserve::Mode),
    )
    .expect("extract");

    let file = root.path().join("file");
    assert_eq!(mode(&file), 0o751);
    assert_ne!(mtime_ms(&file) / 1000, mtime / 1000);
}

#[cfg(unix)]
#[test]
fn applies_no_metadata_when_disabled() {
    let root = TempDir::new();
    let mtime = 1_600_000_000_123;
    let bytes = archive(|writer| {
        writer
            .add_file_with_metadata(
                "file",
                b"data",
                Metadata {
                    mode: 0o751,
                    mtime_ms: mtime,
                    ..Metadata::default()
                },
            )
            .expect("file");
    });

    extract_with(
        &bytes,
        root.path(),
        options(Overwrite::Fail, Preserve::None),
    )
    .expect("extract");

    let file = root.path().join("file");
    assert_eq!(mode(&file) & 0o077, 0);
    assert_ne!(mtime_ms(&file) / 1000, mtime / 1000);
}
