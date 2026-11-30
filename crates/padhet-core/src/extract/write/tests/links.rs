use std::fs;

#[cfg(unix)]
use std::path::Path;

#[cfg(unix)]
use crate::extract::ExtractError;
use crate::extract::{ExtractWriteOptions, Overwrite, Preserve};
use crate::format::Metadata;

use super::{TempDir, archive, extract, extract_with};

#[test]
fn writes_hardlinks_to_extracted_files() {
    let root = TempDir::new();
    let bytes = archive(|writer| {
        writer.add_file("target", b"data").expect("file");
        writer
            .add_hardlink("link", "target", Metadata::default())
            .expect("hardlink");
    });

    extract(&bytes, root.path()).expect("extract");

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;

        let target = fs::metadata(root.path().join("target")).expect("target");
        let link = fs::metadata(root.path().join("link")).expect("link");
        assert_eq!(target.ino(), link.ino());
    }
    assert_eq!(fs::read(root.path().join("link")).expect("link"), b"data");
}

#[cfg(unix)]
#[test]
fn writes_symlinks_last() {
    let root = TempDir::new();
    let bytes = archive(|writer| {
        writer
            .add_symlink("link", "target", Metadata::default())
            .expect("symlink");
        writer.add_file("target", b"data").expect("file");
    });

    extract(&bytes, root.path()).expect("extract");

    assert_eq!(
        fs::read_link(root.path().join("link")).expect("link"),
        Path::new("target")
    );
    assert_eq!(fs::read(root.path().join("link")).expect("target"), b"data");
}

#[cfg(unix)]
#[test]
fn refuses_a_symlink_parent() {
    let root = TempDir::new();
    let outside = TempDir::new();
    fs::write(outside.path().join("file"), b"safe").expect("outside file");
    std::os::unix::fs::symlink(outside.path(), root.path().join("link")).expect("symlink");
    let bytes = archive(|writer| {
        writer.add_file("link/file", b"new").expect("file");
    });

    let error = extract(&bytes, root.path()).expect_err("error");

    assert!(matches!(error, ExtractError::UnsafePath(path) if path.ends_with("link")));
    assert_eq!(
        fs::read(outside.path().join("file")).expect("outside file"),
        b"safe"
    );
}

#[cfg(unix)]
#[test]
fn refuses_an_existing_symlink_destination() {
    let root = TempDir::new();
    let outside = TempDir::new();
    fs::write(outside.path().join("file"), b"safe").expect("outside file");
    std::os::unix::fs::symlink(outside.path().join("file"), root.path().join("link"))
        .expect("symlink");
    let bytes = archive(|writer| {
        writer.add_file("link", b"new").expect("file");
    });

    let error = extract(&bytes, root.path()).expect_err("error");

    assert!(matches!(error, ExtractError::Exists(path) if path.ends_with("link")));
    assert_eq!(
        fs::read(outside.path().join("file")).expect("outside file"),
        b"safe"
    );
}

#[test]
fn links_to_an_untouched_target_when_skipping() {
    let root = TempDir::new();
    fs::write(root.path().join("target"), b"old").expect("existing file");
    let bytes = archive(|writer| {
        writer.add_file("target", b"new").expect("file");
        writer
            .add_hardlink("link", "target", Metadata::default())
            .expect("hardlink");
    });

    let skipped = extract_with(
        &bytes,
        root.path(),
        ExtractWriteOptions {
            overwrite: Overwrite::Skip,
            preserve: Preserve::All,
        },
    )
    .expect("extract");

    assert_eq!(skipped, vec![root.path().join("target")]);
    assert_eq!(
        fs::read(root.path().join("target")).expect("target"),
        b"old"
    );
    assert_eq!(fs::read(root.path().join("link")).expect("link"), b"old");
}
