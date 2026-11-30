//! Command surface.
//!
//! Arguments stay minimal until the command that uses them exists. Clap's
//! default color policy follows the terminal, so redirected output stays plain.

use std::path::PathBuf;
use std::sync::LazyLock;

use clap::{Args, Parser, Subcommand, ValueEnum};
use padhet_core::format::{DEFAULT_BLOCK_SIZE, FORMAT_MAJOR, FORMAT_MINOR, MAX_BLOCK_SIZE};

const KIB: u64 = 1024;
const MIB: u64 = 1024 * 1024;

/// Archive tool for the .pdh format.
#[derive(Debug, Parser)]
#[command(name = "pdh", version = version())]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a new archive.
    #[command(visible_aliases = ["c", "a"])]
    Create(CreateArgs),
    /// Extract entries from an archive.
    #[command(visible_alias = "x")]
    Extract(ExtractArgs),
    /// List entries in an archive.
    #[command(visible_alias = "l")]
    List(ListArgs),
    /// Verify archive integrity.
    #[command(visible_alias = "t")]
    Test(ArchiveArgs),
    /// Show archive header and statistics.
    Info(ArchiveArgs),
}

#[derive(Debug, Args)]
pub struct CreateArgs {
    /// Archive to create.
    pub archive: PathBuf,
    /// Paths to store.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Compression mode.
    #[arg(long, value_enum, default_value_t = Mode::Balanced)]
    pub mode: Mode,
    /// Uncompressed block target, for example 4MiB or 4194304.
    ///
    /// Defaults to 8 MiB. Values above 64 MiB are rejected.
    #[arg(
        long,
        value_name = "SIZE",
        default_value_t = DEFAULT_BLOCK_SIZE,
        value_parser = parse_block_size
    )]
    pub block_size: u32,
    /// Replace an existing archive.
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Mode {
    Store,
    Fast,
    Balanced,
    Max,
}

#[derive(Debug, Args)]
pub struct ExtractArgs {
    /// Archive to read.
    pub archive: PathBuf,
    /// Entries to extract. Defaults to every entry.
    pub paths: Vec<PathBuf>,
    /// Extraction root.
    #[arg(short = 'C', long = "directory", default_value = ".")]
    pub directory: PathBuf,
    /// What to do when a destination already exists.
    #[arg(long, value_enum, default_value_t = OverwriteArg::Never)]
    pub overwrite: OverwriteArg,
    /// Metadata to apply.
    #[arg(long, value_enum, default_value_t = PreserveArg::default())]
    pub preserve: PreserveArg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OverwriteArg {
    Never,
    Always,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PreserveArg {
    All,
    Mode,
    None,
}

impl Default for PreserveArg {
    #[cfg(unix)]
    fn default() -> Self {
        Self::All
    }

    #[cfg(not(unix))]
    fn default() -> Self {
        Self::Mode
    }
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Archive to read.
    pub archive: PathBuf,
    /// Emit one JSON object per entry.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ArchiveArgs {
    /// Archive to read.
    pub archive: PathBuf,
}

/// Both versions matter in bug reports: the crate version says which binary
/// was built, and the format version says what it can read.
fn version() -> &'static str {
    static VERSION: LazyLock<String> = LazyLock::new(|| {
        format!(
            "{} (format {FORMAT_MAJOR}.{FORMAT_MINOR})",
            env!("CARGO_PKG_VERSION")
        )
    });
    VERSION.as_str()
}

fn parse_block_size(value: &str) -> Result<u32, String> {
    let (number, unit) = split_number(value);
    let multiplier = size_multiplier(unit)
        .ok_or_else(|| format!("invalid block size `{value}`: use bytes, KiB, or MiB"))?;
    let number: u64 = number
        .parse()
        .map_err(|_| format!("invalid block size `{value}`"))?;
    let bytes = number
        .checked_mul(multiplier)
        .and_then(|bytes| u32::try_from(bytes).ok())
        .filter(|bytes| (1..=MAX_BLOCK_SIZE).contains(bytes))
        .ok_or_else(|| {
            format!(
                "block size must be between 1 and {} MiB",
                u64::from(MAX_BLOCK_SIZE) / MIB
            )
        })?;
    Ok(bytes)
}

fn split_number(value: &str) -> (&str, &str) {
    let end = value
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(value.len());
    value.split_at(end)
}

fn size_multiplier(unit: &str) -> Option<u64> {
    match unit.to_ascii_lowercase().as_str() {
        "" => Some(1),
        "k" | "kb" | "ki" | "kib" => Some(KIB),
        "m" | "mb" | "mi" | "mib" => Some(MIB),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_size_accepts_bytes() {
        assert_eq!(parse_block_size("1048576"), Ok(1024 * 1024));
    }

    #[test]
    fn block_size_accepts_binary_suffixes() {
        assert_eq!(parse_block_size("4MiB"), Ok(4 * 1024 * 1024));
        assert_eq!(parse_block_size("512KiB"), Ok(512 * 1024));
    }

    #[test]
    fn block_size_accepts_common_suffix_aliases() {
        assert_eq!(parse_block_size("4M"), Ok(4 * 1024 * 1024));
        assert_eq!(parse_block_size("4mb"), Ok(4 * 1024 * 1024));
    }

    #[test]
    fn block_size_accepts_the_minimum_and_maximum() {
        assert_eq!(parse_block_size("1"), Ok(1));
        assert_eq!(parse_block_size("64MiB"), Ok(MAX_BLOCK_SIZE));
    }

    #[test]
    fn block_size_rejects_zero() {
        assert!(parse_block_size("0").is_err());
    }

    #[test]
    fn block_size_rejects_values_above_the_maximum() {
        assert!(parse_block_size("65MiB").is_err());
        assert!(parse_block_size("67108865").is_err());
    }

    #[test]
    fn block_size_rejects_unknown_units() {
        assert!(parse_block_size("8GiB").is_err());
    }

    #[test]
    fn block_size_rejects_a_missing_number() {
        assert!(parse_block_size("MiB").is_err());
        assert!(parse_block_size("").is_err());
    }

    #[test]
    fn block_size_rejects_overflow() {
        assert!(parse_block_size("18446744073709551616").is_err());
    }
}
