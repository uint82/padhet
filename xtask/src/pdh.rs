use std::env;
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, ExitStatus};

use thiserror::Error;

const NAME: &str = "pdh";
const PACKAGE: &str = "padhet-cli";

pub fn wants(requested: &[String]) -> bool {
    requested.is_empty() || requested.iter().any(|name| name == NAME)
}

pub fn build(root: &Path) -> Result<PathBuf, BuildError> {
    eprintln!("building {NAME} in release mode");
    let output = process::Command::new("cargo")
        .current_dir(root)
        .args(["build", "--release", "--locked", "-p", PACKAGE])
        .output()
        .map_err(BuildError::Spawn)?;
    if !output.status.success() {
        return Err(BuildError::Status {
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    Ok(binary(root))
}

pub fn binary(root: &Path) -> PathBuf {
    target_dir(root)
        .join("release")
        .join(format!("{NAME}{}", env::consts::EXE_SUFFIX))
}

fn target_dir(root: &Path) -> PathBuf {
    target_dir_with(root, env::var_os("CARGO_TARGET_DIR").as_deref())
}

fn target_dir_with(root: &Path, configured: Option<&OsStr>) -> PathBuf {
    match configured {
        Some(path) if Path::new(path).is_absolute() => PathBuf::from(path),
        Some(path) => root.join(path),
        None => root.join("target"),
    }
}

#[derive(Debug, Error)]
pub enum BuildError {
    #[error("could not run cargo build for pdh: {0}")]
    Spawn(#[source] io::Error),
    #[error("cargo build for pdh failed with {status}: {stderr}")]
    Status { status: ExitStatus, stderr: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdh_is_wanted_when_no_tools_are_requested() {
        assert!(wants(&[]));
    }

    #[test]
    fn pdh_is_wanted_when_requested() {
        assert!(wants(&["pdh".to_owned()]));
    }

    #[test]
    fn pdh_is_not_wanted_for_other_tools() {
        assert!(!wants(&["zstd-1".to_owned()]));
    }

    #[test]
    fn target_dir_defaults_to_the_workspace_target() {
        assert_eq!(
            target_dir_with(Path::new("/repo"), None),
            Path::new("/repo/target")
        );
    }

    #[test]
    fn target_dir_honors_a_relative_override() {
        assert_eq!(
            target_dir_with(Path::new("/repo"), Some(OsStr::new("build"))),
            Path::new("/repo/build")
        );
    }

    #[test]
    fn target_dir_honors_an_absolute_override() {
        assert_eq!(
            target_dir_with(Path::new("/repo"), Some(OsStr::new("/tmp/build"))),
            Path::new("/tmp/build")
        );
    }

    #[test]
    fn binary_uses_the_release_directory() {
        assert_eq!(
            binary(Path::new("/repo")),
            Path::new("/repo/target/release").join(format!("pdh{}", env::consts::EXE_SUFFIX))
        );
    }
}
