//! Core types for reading and writing `.pdh` archives.
//!
//! TODO: implement the container and block codec.

#[cfg(fuzzing)]
pub mod codec;
#[cfg(not(fuzzing))]
mod codec;
