//! The `.pdh` container format.

mod crc32c;
mod error;
mod index;
mod writer;

pub use error::WriteError;
pub use writer::{WriteOptions, Writer};

/// Default uncompressed block size, 8 MiB.
pub const DEFAULT_BLOCK_SIZE: u32 = 8 * 1024 * 1024;

/// Maximum uncompressed block size, 64 MiB.
pub const MAX_BLOCK_SIZE: u32 = 64 * 1024 * 1024;

/// Maximum path length in bytes.
pub const MAX_PATH_LEN: usize = 4096;

const MAGIC: [u8; 8] = [0x50, 0x44, 0x48, 0x89, 0x0d, 0x0a, 0x1a, 0x0a];
const FORMAT_MAJOR: u16 = 0;
const FORMAT_MINOR: u16 = 1;
const METADATA_VERSION: u8 = 1;
const PREAMBLE_LEN: usize = 32;
const ARCHIVE_HEADER_LEN: usize = 36;
const BLOCK_HEADER_LEN: usize = 24;
const BLOCK_TYPE_DATA: u8 = 0;
const BLOCK_FLAG_LAST: u8 = 1 << 1;
const FILTER_NONE: u8 = 0;
const FOOTER_LEN: usize = 40;
const INDEX_MAGIC: [u8; 4] = *b"PDHI";
const INDEX_HEADER_LEN: usize = 32;
const STORE_CODEC: u8 = 0;
const INDEX_CODEC: u8 = 0;
