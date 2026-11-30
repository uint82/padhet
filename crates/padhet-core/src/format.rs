//! The `.pdh` container format.

mod crc32c;
mod error;
mod index;
mod limits;
mod metadata;
mod random;
mod read_error;
mod reader;
mod writer;

#[cfg(test)]
pub(crate) use crc32c::crc32c as crc32c_checksum;
pub use error::WriteError;
pub use limits::ReadLimits;
pub use metadata::Metadata;
pub use random::{Entry, EntryStats, EntryType, RandomAccessReader};
pub use read_error::ReadError;
pub use reader::{ArchiveHeader, Block, Reader};
pub use writer::{WriteOptions, Writer};

/// Default uncompressed block size, 8 MiB.
pub const DEFAULT_BLOCK_SIZE: u32 = 8 * 1024 * 1024;

/// Maximum uncompressed block size, 64 MiB.
pub const MAX_BLOCK_SIZE: u32 = 64 * 1024 * 1024;

/// Maximum path length in bytes.
pub const MAX_PATH_LEN: usize = 4096;

/// Maximum metadata TLV length in bytes.
pub const MAX_TLV_LEN: u32 = 16 * 1024 * 1024;

/// Maximum metadata TLVs per entry.
pub const MAX_XATTR_COUNT: u32 = 65_535;

/// Major version of the `.pdh` format this crate reads and writes.
pub const FORMAT_MAJOR: u16 = 0;

/// Minor version of the `.pdh` format this crate reads and writes.
pub const FORMAT_MINOR: u16 = 1;

const MAGIC: [u8; 8] = [0x50, 0x44, 0x48, 0x89, 0x0d, 0x0a, 0x1a, 0x0a];
const METADATA_VERSION: u8 = 1;
const PREAMBLE_LEN: usize = 32;
const ARCHIVE_HEADER_LEN: usize = 36;
const BLOCK_HEADER_LEN: usize = 24;
const BLOCK_TYPE_DATA: u8 = 0;
const BLOCK_TYPE_PADDING: u8 = 1;
const BLOCK_TYPE_RECOVERY: u8 = 2;
const BLOCK_FLAG_ENCRYPTED: u8 = 1 << 0;
const BLOCK_FLAG_LAST: u8 = 1 << 1;
const KNOWN_BLOCK_FLAGS: u8 = BLOCK_FLAG_ENCRYPTED | BLOCK_FLAG_LAST;
const FILTER_NONE: u8 = 0;
const FOOTER_LEN: usize = 40;
const INDEX_MAGIC: [u8; 4] = *b"PDHI";
const INDEX_HEADER_LEN: usize = 32;
const STORE_CODEC: u8 = 0;
const INDEX_CODEC: u8 = 0;
const FLAG_HEADER_ENCRYPTED: u64 = 1 << 0;
const FLAG_INDEX_ENCRYPTED: u64 = 1 << 1;
const KNOWN_ARCHIVE_FLAGS: u64 = 0b1_1111;
