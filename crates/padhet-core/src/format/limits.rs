use super::read_error::ReadError;

const DEFAULT_MAX_RATIO: u64 = 1000;

/// Limits applied while reading entry data.
///
/// `None` disables a limit. The default caps the expansion ratio at 1000:1
/// and leaves the entry size bounded only by the format limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadLimits {
    /// Maximum logical size of one entry in bytes.
    pub max_entry_size: Option<u64>,
    /// Maximum logical size divided by stored bytes.
    pub max_ratio: Option<u64>,
}

impl Default for ReadLimits {
    fn default() -> Self {
        Self {
            max_entry_size: None,
            max_ratio: Some(DEFAULT_MAX_RATIO),
        }
    }
}

impl ReadLimits {
    pub(crate) fn check_entry(&self, size: u64, stored: u64) -> Result<(), ReadError> {
        if self.max_entry_size.is_some_and(|limit| size > limit) {
            return Err(ReadError::LimitExceeded("entry size"));
        }
        if let Some(ratio) = self.max_ratio {
            if stored.checked_mul(ratio).is_some_and(|limit| size > limit) {
                return Err(ReadError::LimitExceeded("expansion ratio"));
            }
        }
        Ok(())
    }
}
