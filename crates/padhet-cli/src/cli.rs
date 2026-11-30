//! Command surface.
//!
//! Arguments stay minimal until the command that uses them exists. Clap's
//! default color policy follows the terminal, so redirected output stays plain.

use std::path::PathBuf;
use std::sync::LazyLock;

use clap::{Args, Parser, Subcommand, ValueEnum};
use padhet_core::format::{FORMAT_MAJOR, FORMAT_MINOR};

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
