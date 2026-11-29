//! Block codecs and their shared error type.
//!
//! TODO: implement the container and the remaining block modes.

use std::error::Error;
use std::fmt;

/// Block compression mode, stored in the block header by the container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Codec {
    /// Copies the block unchanged.
    Store,
    /// Greedy LZ77 parse with the shared token coder.
    Fast,
    /// Optimal parse with the shared token coder.
    Balanced,
}

impl Codec {
    pub(crate) const fn id(self) -> u8 {
        match self {
            Self::Store => 0,
            Self::Fast => 1,
            Self::Balanced => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    Range(range::RangeError),
    InvalidDistance,
    InvalidLength,
    InvalidStoredLength,
    InvalidToken,
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Range(error) => write!(f, "range coder error: {error}"),
            Self::InvalidDistance => f.write_str("match distance is out of range"),
            Self::InvalidLength => f.write_str("match length is out of range"),
            Self::InvalidStoredLength => f.write_str("stored length does not match raw length"),
            Self::InvalidToken => f.write_str("invalid token"),
        }
    }
}

impl Error for CodecError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Range(error) => Some(error),
            _ => None,
        }
    }
}

impl From<range::RangeError> for CodecError {
    fn from(error: range::RangeError) -> Self {
        Self::Range(error)
    }
}

#[allow(dead_code)]
pub mod block;
pub(crate) mod entropy;
pub(crate) mod greedy_parser;
pub(crate) mod match_finder;
pub(crate) mod optimal_parser;
pub(crate) mod range;
pub(crate) mod token_coder;
