use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::extract::ExtractError;

use super::io_error;

pub(super) const TEMP_PREFIX: &str = ".pdh-tmp-";
const TEMP_ATTEMPTS: u8 = 16;
#[cfg(unix)]
const TEMP_MODE: u32 = 0o600;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) struct TempFile {
    path: PathBuf,
    armed: bool,
}

impl TempFile {
    pub(super) fn create(parent: &Path) -> Result<(Self, File), ExtractError> {
        for _ in 0..TEMP_ATTEMPTS {
            let path = temp_path(parent);
            match open_temp(&path) {
                Ok(file) => {
                    return Ok((Self { path, armed: true }, file));
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(source) => return Err(io_error(path, source)),
            }
        }
        Err(io_error(
            parent.join(TEMP_PREFIX),
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "could not create a temporary file",
            ),
        ))
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn keep(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn temp_path(parent: &Path) -> PathBuf {
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!("{TEMP_PREFIX}{:x}-{counter:x}", std::process::id()))
}

fn open_temp(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(TEMP_MODE);
    }
    options.open(path)
}
