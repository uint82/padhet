use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use padhet_core::Codec;
use padhet_core::extract::{
    ExtractOptions, ExtractPlan, ExtractWriteOptions, Overwrite, PlanError, PlannedKind, Preserve,
};
use padhet_core::format::{RandomAccessReader, WriteOptions, Writer};
use padhet_core::safety::PathError;

const ARCHIVE_ID: [u8; 16] = [0x33; 16];

fn archive(add: impl FnOnce(&mut Writer<Vec<u8>>)) -> Vec<u8> {
    let options = WriteOptions {
        archive_id: ARCHIVE_ID,
        created_unix_ms: 0,
        block_size: 1024,
        codec: Codec::Store,
    };
    let mut writer = Writer::new(Vec::new(), options).expect("writer");
    add(&mut writer);
    writer.finish().expect("finish")
}

fn plan(bytes: &[u8]) -> Result<ExtractPlan, PlanError> {
    let mut reader = RandomAccessReader::new(Cursor::new(bytes)).expect("reader");
    ExtractPlan::build(&mut reader, &ExtractOptions::new(std::env::temp_dir()))
}

#[test]
fn plans_an_archive_through_the_public_api() {
    let bytes = archive(|writer| {
        writer.add_file("file", b"data").expect("file");
    });
    let plan = plan(&bytes).expect("plan");

    assert_eq!(plan.entries().len(), 1);
    assert_eq!(plan.entries()[0].kind, PlannedKind::File);
    assert_eq!(plan.total_size(), 4);
}

#[test]
fn rejects_a_parent_path_through_the_public_api() {
    let bytes = archive(|writer| {
        writer.add_file("../escape", b"data").expect("file");
    });
    let error = plan(&bytes).expect_err("error");

    assert!(matches!(
        error,
        PlanError::Path {
            cause: PathError::ParentComponent,
            ..
        }
    ));
}

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir() -> PathBuf {
    loop {
        let counter = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "padhet-extract-api-{}-{counter}",
            std::process::id()
        ));
        match fs::create_dir(&path) {
            Ok(()) => return fs::canonicalize(&path).expect("canonical temp dir"),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => panic!("create temp dir: {error}"),
        }
    }
}

#[test]
fn extracts_an_archive_through_the_public_api() {
    let root = temp_dir();
    let bytes = archive(|writer| {
        writer.add_file("file", b"data").expect("file");
    });
    let mut reader = RandomAccessReader::new(Cursor::new(bytes.as_slice())).expect("reader");
    let plan = ExtractPlan::build(&mut reader, &ExtractOptions::new(&root)).expect("plan");

    plan.extract(&mut reader).expect("extract");

    assert_eq!(fs::read(root.join("file")).expect("file"), b"data");
    fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn skips_existing_destinations_through_the_public_api() {
    let root = temp_dir();
    fs::write(root.join("file"), b"old").expect("existing file");
    let bytes = archive(|writer| {
        writer.add_file("file", b"new").expect("file");
    });
    let mut reader = RandomAccessReader::new(Cursor::new(bytes.as_slice())).expect("reader");
    let plan = ExtractPlan::build(&mut reader, &ExtractOptions::new(&root)).expect("plan");
    let options = ExtractWriteOptions {
        overwrite: Overwrite::Skip,
        preserve: Preserve::All,
    };

    assert_eq!(
        plan.replaceable_destinations().expect("destinations"),
        vec![root.join("file")]
    );
    let skipped = plan.extract_with(&mut reader, &options).expect("extract");

    assert_eq!(skipped, vec![root.join("file")]);
    assert_eq!(fs::read(root.join("file")).expect("file"), b"old");
    fs::remove_dir_all(root).expect("cleanup");
}
