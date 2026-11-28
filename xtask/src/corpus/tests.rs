use std::fs;
use std::io::Write;
use std::path::Path;

use super::*;
use crate::manifest::File as CorpusFile;

fn digest(data: &[u8]) -> Sha256 {
    let mut writer = Sha256Writer::new(Vec::new());
    writer.write_all(data).expect("hash data");
    writer.finish()
}

fn write_corpus_file(root: &Path, name: &str, path: &str, data: &[u8]) {
    let path = root.join(CORPUS_DIR).join(name).join(path);
    fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
    fs::write(path, data).expect("write file");
}

fn file_manifest(root: &Path, data: &[u8]) -> Manifest {
    write_corpus_file(root, "sample", "data.bin", data);
    Manifest {
        version: 1,
        corpora: vec![Corpus {
            name: "sample".to_owned(),
            description: "test".to_owned(),
            license: "test".to_owned(),
            archive: None,
            files: vec![CorpusFile {
                path: "data.bin".to_owned(),
                url: "https://example.com/data.bin".to_owned(),
                sha256: digest(data),
                size: data.len() as u64,
            }],
        }],
    }
}

fn archive_manifest(root: &Path, data: &[u8]) -> Manifest {
    let sha256 = digest(data);
    let paths = Paths::new(root, "sample");
    fs::create_dir_all(&paths.dir).expect("create corpus dir");
    fs::create_dir_all(paths.cache.parent().expect("cache parent")).expect("create cache dir");
    fs::write(&paths.cache, data).expect("write cache");
    fs::create_dir_all(paths.state.parent().expect("state parent")).expect("create state dir");
    fs::write(&paths.state, format!("{sha256}\n")).expect("write state");

    Manifest {
        version: 1,
        corpora: vec![Corpus {
            name: "sample".to_owned(),
            description: "test".to_owned(),
            license: "test".to_owned(),
            archive: Some(Archive {
                url: "https://example.com/sample.zip".to_owned(),
                sha256,
                size: data.len() as u64,
            }),
            files: Vec::new(),
        }],
    }
}

#[test]
fn fetch_skips_a_current_archive() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = archive_manifest(temp.path(), b"cached archive");
    fetch(temp.path(), &manifest, &[]).expect("fetch");
}

#[test]
fn fetch_skips_matching_files() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = file_manifest(temp.path(), b"data");
    fetch(temp.path(), &manifest, &[]).expect("fetch");
}

#[test]
fn verify_accepts_matching_files() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = file_manifest(temp.path(), b"data");
    verify(temp.path(), &manifest, &[]).expect("verify");
}

#[test]
fn verify_accepts_a_current_archive() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = archive_manifest(temp.path(), b"cached archive");
    verify(temp.path(), &manifest, &[]).expect("verify");
}

#[test]
fn verify_rejects_a_missing_file() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = file_manifest(temp.path(), b"data");
    fs::remove_file(temp.path().join(CORPUS_DIR).join("sample/data.bin")).expect("remove");
    assert!(matches!(
        verify(temp.path(), &manifest, &[]),
        Err(CorpusError::VerificationFailed { failures: 1 })
    ));
}

#[test]
fn verify_rejects_a_changed_file() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = file_manifest(temp.path(), b"data");
    write_corpus_file(temp.path(), "sample", "data.bin", b"changed");
    assert!(matches!(
        verify(temp.path(), &manifest, &[]),
        Err(CorpusError::VerificationFailed { failures: 1 })
    ));
}

#[test]
fn verify_rejects_a_changed_archive() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = archive_manifest(temp.path(), b"cached archive");
    let paths = Paths::new(temp.path(), "sample");
    fs::write(paths.cache, b"changed").expect("write cache");
    assert!(matches!(
        verify(temp.path(), &manifest, &[]),
        Err(CorpusError::VerificationFailed { failures: 1 })
    ));
}

#[test]
fn verify_rejects_a_stale_state_marker() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = archive_manifest(temp.path(), b"cached archive");
    let paths = Paths::new(temp.path(), "sample");
    fs::write(paths.state, "stale\n").expect("write state");
    assert!(matches!(
        verify(temp.path(), &manifest, &[]),
        Err(CorpusError::VerificationFailed { failures: 1 })
    ));
}

#[test]
fn verify_counts_every_failure() {
    let temp = tempfile::tempdir().expect("temp dir");
    let manifest = Manifest {
        version: 1,
        corpora: vec![
            Corpus {
                name: "one".to_owned(),
                description: "test".to_owned(),
                license: "test".to_owned(),
                archive: None,
                files: vec![CorpusFile {
                    path: "data.bin".to_owned(),
                    url: "https://example.com/one".to_owned(),
                    sha256: digest(b"one"),
                    size: 3,
                }],
            },
            Corpus {
                name: "two".to_owned(),
                description: "test".to_owned(),
                license: "test".to_owned(),
                archive: None,
                files: vec![CorpusFile {
                    path: "data.bin".to_owned(),
                    url: "https://example.com/two".to_owned(),
                    sha256: digest(b"two"),
                    size: 3,
                }],
            },
        ],
    };
    assert!(matches!(
        verify(temp.path(), &manifest, &[]),
        Err(CorpusError::VerificationFailed { failures: 2 })
    ));
}
