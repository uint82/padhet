use std::error::Error;
use std::fmt;
use std::io;

use super::{MAX_BLOCK_SIZE, MAX_PATH_LEN};

/// Errors returned while writing an archive.
#[derive(Debug)]
#[non_exhaustive]
pub enum WriteError {
    Io(io::Error),
    InvalidBlockSize(u32),
    EmptyPath,
    PathTooLong(usize),
    EmptyLink,
    LinkTooLong(usize),
    InvalidMetadata(&'static str),
    TooLarge(&'static str),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "i/o error: {error}"),
            Self::InvalidBlockSize(size) => {
                write!(f, "block size {size} is outside 1..={MAX_BLOCK_SIZE}")
            }
            Self::EmptyPath => f.write_str("entry path is empty"),
            Self::PathTooLong(len) => {
                write!(f, "entry path is {len} bytes, limit is {MAX_PATH_LEN}")
            }
            Self::EmptyLink => f.write_str("link target is empty"),
            Self::LinkTooLong(len) => {
                write!(f, "link target is {len} bytes, limit is {MAX_PATH_LEN}")
            }
            Self::InvalidMetadata(field) => write!(f, "invalid metadata field: {field}"),
            Self::TooLarge(what) => write!(f, "{what} exceeds the format limit"),
        }
    }
}

impl Error for WriteError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for WriteError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
