use std::path::Path;

use super::{MAX_SOURCE_BYTES, Manifest, ManifestError};

const SHA: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn parse_manifest(text: &str) -> Result<Manifest, ManifestError> {
    Manifest::parse(text, Path::new("corpus.toml"))
}

fn archive_manifest() -> String {
    format!(
        r#"
version = 1

[[corpus]]
name = "silesia"
description = "test corpus"
license = "test"
archive = {{ url = "https://example.com/silesia.zip", sha256 = "{SHA}", size = 10 }}
"#
    )
}

fn file_manifest() -> String {
    format!(
        r#"
version = 1

[[corpus]]
name = "mixed"
description = "test corpus"
license = "test"

[[corpus.files]]
path = "logs/access.log"
url = "https://example.com/access.log"
sha256 = "{SHA}"
size = 5
"#
    )
}

#[test]
fn archive_corpus_parses() {
    let manifest = parse_manifest(&archive_manifest()).expect("valid manifest");
    assert_eq!(manifest.corpora[0].source_size(), 10);
}

#[test]
fn file_corpus_parses() {
    let manifest = parse_manifest(&file_manifest()).expect("valid manifest");
    assert_eq!(manifest.corpora[0].source_size(), 5);
}

#[test]
fn archive_and_files_is_rejected() {
    let text = archive_manifest()
        + r#"
[[corpus.files]]
path = "extra"
url = "https://example.com/extra"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
size = 1
"#;
    assert!(matches!(
        parse_manifest(&text),
        Err(ManifestError::InvalidSource(name)) if name == "silesia"
    ));
}

#[test]
fn empty_source_is_rejected() {
    let text = r#"
version = 1

[[corpus]]
name = "empty"
description = "test"
license = "test"
"#;
    assert!(matches!(
        parse_manifest(text),
        Err(ManifestError::InvalidSource(name)) if name == "empty"
    ));
}

#[test]
fn duplicate_corpus_names_are_rejected() {
    let text = archive_manifest()
        + r#"
[[corpus]]
name = "silesia"
description = "again"
license = "test"
archive = { url = "https://example.com/again.zip", sha256 = "0000000000000000000000000000000000000000000000000000000000000000", size = 1 }
"#;
    assert!(matches!(
        parse_manifest(&text),
        Err(ManifestError::DuplicateCorpus(name)) if name == "silesia"
    ));
}

#[test]
fn invalid_names_are_rejected() {
    for name in ["Silesia", "-silesia", "silesia-", "sile_sia", ""] {
        let text = archive_manifest().replace("name = \"silesia\"", &format!("name = \"{name}\""));
        assert!(
            matches!(parse_manifest(&text), Err(ManifestError::InvalidName(_))),
            "{name} should be rejected"
        );
    }
}

#[test]
fn empty_description_is_rejected() {
    let text = archive_manifest().replace("description = \"test corpus\"", "description = \" \"");
    assert!(matches!(
        parse_manifest(&text),
        Err(ManifestError::EmptyField { field, .. }) if field == "description"
    ));
}

#[test]
fn http_urls_are_rejected() {
    let text = archive_manifest().replace("https://example.com", "http://example.com");
    assert!(matches!(
        parse_manifest(&text),
        Err(ManifestError::InvalidUrl { .. })
    ));
}

#[test]
fn unsafe_paths_are_rejected() {
    for path in ["../x", "/x", "a\\\\b", "a//b", "./a", "a/../b", "C:/x"] {
        let text = file_manifest().replace("logs/access.log", path);
        assert!(
            matches!(
                parse_manifest(&text),
                Err(ManifestError::InvalidPath { .. })
            ),
            "{path} should be rejected"
        );
    }
}

#[test]
fn duplicate_file_paths_are_rejected() {
    let text = file_manifest()
        + r#"
[[corpus.files]]
path = "logs/access.log"
url = "https://example.com/again.log"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
size = 1
"#;
    assert!(matches!(
        parse_manifest(&text),
        Err(ManifestError::DuplicateFile { .. })
    ));
}

#[test]
fn unknown_selection_is_rejected() {
    let manifest = parse_manifest(&archive_manifest()).expect("valid manifest");
    assert!(matches!(
        manifest.select(&["missing".to_owned()]),
        Err(ManifestError::UnknownCorpus(name)) if name == "missing"
    ));
}

#[test]
fn selection_preserves_manifest_order() {
    let text = archive_manifest()
        + r#"
[[corpus]]
name = "enwik8"
description = "test corpus"
license = "test"
archive = { url = "https://example.com/enwik8.zip", sha256 = "0000000000000000000000000000000000000000000000000000000000000000", size = 1 }
"#;
    let manifest = parse_manifest(&text).expect("valid manifest");
    let selected = manifest
        .select(&["enwik8".to_owned(), "silesia".to_owned()])
        .expect("known corpora");
    assert_eq!(
        selected
            .iter()
            .map(|corpus| corpus.name.as_str())
            .collect::<Vec<_>>(),
        ["silesia", "enwik8"]
    );
}

#[test]
fn invalid_toml_is_a_parse_error() {
    assert!(matches!(
        parse_manifest("version ="),
        Err(ManifestError::Parse { .. })
    ));
}

#[test]
fn unsupported_version_is_rejected() {
    let text = archive_manifest().replace("version = 1", "version = 2");
    assert!(matches!(
        parse_manifest(&text),
        Err(ManifestError::Version(2))
    ));
}

#[test]
fn empty_manifest_is_rejected() {
    assert!(matches!(
        parse_manifest("version = 1\n"),
        Err(ManifestError::NoCorpora)
    ));
}

#[test]
fn zero_size_is_rejected() {
    let text = archive_manifest().replace("size = 10", "size = 0");
    assert!(matches!(
        parse_manifest(&text),
        Err(ManifestError::InvalidSize { size: 0, .. })
    ));
}

#[test]
fn oversized_source_is_rejected() {
    let text = archive_manifest().replace("size = 10", &format!("size = {}", MAX_SOURCE_BYTES + 1));
    assert!(matches!(
        parse_manifest(&text),
        Err(ManifestError::InvalidSize { .. })
    ));
}
