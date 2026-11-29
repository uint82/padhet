use std::error::Error;
use std::fmt;
use std::io;

use crate::CodecError;

/// Errors returned while reading an archive.
#[derive(Debug)]
#[non_exhaustive]
pub enum ReadError {
    /// The input ended before a complete record could be read.
    Io(io::Error),
    /// The leading magic bytes do not identify a `.pdh` archive.
    BadMagic,
    /// The format major version is newer than this crate supports.
    UnsupportedVersion { major: u16, minor: u16 },
    /// A feature defined by the format is not implemented.
    Unsupported(&'static str),
    /// A field held an invalid value; the second item is the value.
    Invalid(&'static str, u64),
    /// A section failed CRC validation; expected then actual.
    CrcMismatch(&'static str, u32, u32),
    /// A declared length exceeds a format limit.
    TooLarge(&'static str),
    /// A safety limit stopped the read.
    LimitExceeded(&'static str),
    /// A block payload could not be decoded.
    Decode(CodecError),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "i/o error: {error}"),
            Self::BadMagic => f.write_str("not a .pdh archive"),
            Self::UnsupportedVersion { major, minor } => {
                write!(f, "format version {major}.{minor} is not supported")
            }
            Self::Unsupported(feature) => write!(f, "unsupported {feature}"),
            Self::Invalid(field, value) => write!(f, "invalid {field}: {value}"),
            Self::CrcMismatch(section, expected, actual) => write!(
                f,
                "{section} CRC32C mismatch: expected {expected:08x}, got {actual:08x}"
            ),
            Self::TooLarge(what) => write!(f, "{what} exceeds the format limit"),
            Self::LimitExceeded(what) => write!(f, "safety limit exceeded: {what}"),
            Self::Decode(error) => write!(f, "block decode failed: {error}"),
        }
    }
}

impl Error for ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Decode(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for ReadError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
