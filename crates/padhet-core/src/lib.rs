//! Core types for reading and writing `.pdh` archives.

pub mod extract;
pub mod format;
pub mod safety;

#[cfg(fuzzing)]
pub mod codec;
#[cfg(not(fuzzing))]
mod codec;

pub use codec::{Codec, CodecError};
