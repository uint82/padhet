/// Portable metadata stored with an archive entry.
///
/// Ownership is optional because the format uses `0xFFFFFFFF` to mean that
/// the archive does not record an owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Metadata {
    /// POSIX mode bits, including setuid, setgid, and sticky bits, or Windows file attributes.
    pub mode: u32,
    /// Owner user id.
    pub uid: Option<u32>,
    /// Owner group id.
    pub gid: Option<u32>,
    /// Modification time in milliseconds since the Unix epoch, UTC.
    pub mtime_ms: i64,
}

pub(crate) const UNKNOWN_ID: u32 = u32::MAX;
