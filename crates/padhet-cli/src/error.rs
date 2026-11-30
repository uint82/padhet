//! Command failures after parsing.
//!
//! Clap reports usage errors itself, so this type covers the errors that
//! happen while a command runs. The codes come from `docs/design/cli.md`.

use std::error::Error;
use std::fmt;
use std::io;

use padhet_core::extract::{ExtractError, PlanError};
use padhet_core::format::ReadError;

/// Process exit codes defined by the CLI specification.
// Success and Usage come from outside this type: main returns the first and
// clap returns the second.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ExitCode {
    Success = 0,
    General = 1,
    Usage = 2,
    Integrity = 3,
    Password = 4,
    Io = 5,
    Unsupported = 6,
    SafetyLimit = 7,
}

impl ExitCode {
    /// Returns the code as a byte for [`std::process::ExitCode`].
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// An error that maps to one of the documented exit codes.
// Commands construct these variants as they land, so not every code has a
// producer yet.
#[allow(dead_code)]
#[derive(Debug)]
pub enum CliError {
    General(String),
    Integrity(String),
    Password(String),
    Io(io::Error),
    Unsupported(String),
    SafetyLimit(String),
    /// A failure while reading one entry.
    Entry {
        /// Path of the entry being read.
        path: String,
        /// The underlying failure.
        cause: Box<CliError>,
    },
}

impl CliError {
    /// Returns the exit code for this error.
    pub const fn exit_code(&self) -> ExitCode {
        match self {
            Self::General(_) => ExitCode::General,
            Self::Integrity(_) => ExitCode::Integrity,
            Self::Password(_) => ExitCode::Password,
            Self::Io(_) => ExitCode::Io,
            Self::Unsupported(_) => ExitCode::Unsupported,
            Self::SafetyLimit(_) => ExitCode::SafetyLimit,
            Self::Entry { cause, .. } => cause.exit_code(),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::General(message) => f.write_str(message),
            Self::Integrity(message) => write!(f, "integrity failure: {message}"),
            Self::Password(message) => write!(f, "password error: {message}"),
            Self::Io(error) => write!(f, "i/o error: {error}"),
            Self::Unsupported(message) => f.write_str(message),
            Self::SafetyLimit(message) => write!(f, "safety limit exceeded: {message}"),
            Self::Entry { path, cause } => write!(f, "entry '{path}': {cause}"),
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Entry { cause, .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}

impl From<io::Error> for CliError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<ReadError> for CliError {
    fn from(error: ReadError) -> Self {
        let message = error.to_string();
        match error {
            ReadError::Io(error) => Self::Io(error),
            ReadError::CrcMismatch(..) | ReadError::Decode(_) => Self::Integrity(message),
            ReadError::UnsupportedVersion { .. } | ReadError::Unsupported(_) => {
                Self::Unsupported(message)
            }
            ReadError::LimitExceeded(_) => Self::SafetyLimit(message),
            ReadError::BadMagic | ReadError::Invalid(..) | ReadError::TooLarge(_) => {
                Self::General(message)
            }
            _ => Self::General(message),
        }
    }
}

impl From<PlanError> for CliError {
    fn from(error: PlanError) -> Self {
        match error {
            PlanError::Root { source, .. } => Self::Io(source),
            PlanError::Read(error) => Self::from(error),
            PlanError::UnsupportedEntry { .. } => Self::Unsupported(error.to_string()),
            PlanError::LimitExceeded(_) => Self::SafetyLimit(error.to_string()),
            _ => Self::General(error.to_string()),
        }
    }
}

impl From<ExtractError> for CliError {
    fn from(error: ExtractError) -> Self {
        match error {
            ExtractError::Read { path, source } => Self::Entry {
                path,
                cause: Box::new(Self::from(source)),
            },
            ExtractError::Io { path, source } => Self::Entry {
                path: path.display().to_string(),
                cause: Box::new(Self::Io(source)),
            },
            ExtractError::Cleanup {
                path,
                source,
                original,
            } => Self::Io(io::Error::new(
                source.kind(),
                format!(
                    "cannot remove `{}` after extraction failed: {source} ({original})",
                    path.display()
                ),
            )),
            other => Self::General(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_code_values_match_the_cli_specification() {
        assert_eq!(ExitCode::Success.as_u8(), 0);
        assert_eq!(ExitCode::General.as_u8(), 1);
        assert_eq!(ExitCode::Usage.as_u8(), 2);
        assert_eq!(ExitCode::Integrity.as_u8(), 3);
        assert_eq!(ExitCode::Password.as_u8(), 4);
        assert_eq!(ExitCode::Io.as_u8(), 5);
        assert_eq!(ExitCode::Unsupported.as_u8(), 6);
        assert_eq!(ExitCode::SafetyLimit.as_u8(), 7);
    }

    #[test]
    fn each_error_kind_maps_to_its_exit_code() {
        let cases = [
            (CliError::General("x".into()), ExitCode::General),
            (CliError::Integrity("x".into()), ExitCode::Integrity),
            (CliError::Password("x".into()), ExitCode::Password),
            (CliError::from(io::Error::other("x")), ExitCode::Io),
            (CliError::Unsupported("x".into()), ExitCode::Unsupported),
            (CliError::SafetyLimit("x".into()), ExitCode::SafetyLimit),
        ];

        for (error, expected) in cases {
            assert_eq!(error.exit_code(), expected);
        }
    }

    #[test]
    fn read_errors_map_to_their_exit_codes() {
        let cases = [
            (ReadError::BadMagic, ExitCode::General),
            (
                ReadError::UnsupportedVersion { major: 1, minor: 0 },
                ExitCode::Unsupported,
            ),
            (ReadError::CrcMismatch("index", 1, 2), ExitCode::Integrity),
            (ReadError::TooLarge("index"), ExitCode::General),
            (ReadError::LimitExceeded("index"), ExitCode::SafetyLimit),
        ];

        for (error, expected) in cases {
            assert_eq!(CliError::from(error).exit_code(), expected);
        }
    }

    #[test]
    fn extraction_errors_map_to_their_exit_codes() {
        let read = ExtractError::Read {
            path: "a.txt".into(),
            source: ReadError::CrcMismatch("block", 1, 2),
        };
        let io_error = ExtractError::Io {
            path: "a.txt".into(),
            source: io::Error::other("disk full"),
        };
        let exists = ExtractError::Exists("a.txt".into());

        assert_eq!(CliError::from(read).exit_code(), ExitCode::Integrity);
        assert_eq!(CliError::from(io_error).exit_code(), ExitCode::Io);
        assert_eq!(CliError::from(exists).exit_code(), ExitCode::General);
    }

    #[test]
    fn io_errors_keep_their_source() {
        let error = CliError::from(io::Error::other("disk on fire"));

        assert!(error.source().is_some());
    }

    #[test]
    fn entry_errors_keep_the_cause_exit_code() {
        let error = CliError::Entry {
            path: "a.txt".into(),
            cause: Box::new(CliError::Integrity("bad CRC".into())),
        };

        assert_eq!(error.exit_code(), ExitCode::Integrity);
        assert_eq!(
            error.to_string(),
            "entry 'a.txt': integrity failure: bad CRC"
        );
    }
}
