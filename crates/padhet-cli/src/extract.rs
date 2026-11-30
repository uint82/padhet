//! Archive extraction.
//!
//! The CLI only selects policies and reports results. Planning, path checks,
//! and writes stay in the core extraction pipeline.

use std::fs::File;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

use padhet_core::extract::{ExtractOptions, ExtractPlan, ExtractWriteOptions, Overwrite, Preserve};
use padhet_core::format::RandomAccessReader;

use crate::cli::{ExtractArgs, OverwriteArg, PreserveArg};
use crate::error::CliError;

/// Extracts archive entries below the selected directory.
pub fn run(args: ExtractArgs) -> Result<(), CliError> {
    if !args.paths.is_empty() {
        return Err(CliError::Unsupported(
            "extracting selected entries is not implemented yet".into(),
        ));
    }
    let file = File::open(&args.archive)?;
    let mut reader = RandomAccessReader::new(file)?;
    let options = ExtractOptions::new(args.directory.clone());
    let plan = ExtractPlan::build(&mut reader, &options)?;
    let write_options = ExtractWriteOptions {
        overwrite: resolve_overwrite(args.overwrite, &plan)?,
        preserve: preserve(args.preserve),
    };
    let skipped = plan.extract_with(&mut reader, &write_options)?;
    warn_skipped(&skipped);
    Ok(())
}

fn resolve_overwrite(policy: OverwriteArg, plan: &ExtractPlan) -> Result<Overwrite, CliError> {
    match policy {
        OverwriteArg::Never => Ok(Overwrite::Skip),
        OverwriteArg::Always => Ok(Overwrite::Replace),
        OverwriteArg::Ask if !io::stdin().is_terminal() => Ok(Overwrite::Skip),
        OverwriteArg::Ask => confirm_replace(plan),
    }
}

fn confirm_replace(plan: &ExtractPlan) -> Result<Overwrite, CliError> {
    let count = plan.replaceable_destinations()?.len();
    if count == 0 {
        return Ok(Overwrite::Skip);
    }
    let noun = if count == 1 {
        "destination"
    } else {
        "destinations"
    };
    eprint!("pdh: replace {count} existing {noun}? [y/N] ");
    io::stderr().flush()?;
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer)? == 0 {
        return Ok(Overwrite::Skip);
    }
    let accepted = matches!(answer.trim(), "y" | "Y" | "yes" | "Yes" | "YES");
    Ok(if accepted {
        Overwrite::Replace
    } else {
        Overwrite::Skip
    })
}

fn preserve(value: PreserveArg) -> Preserve {
    match value {
        PreserveArg::All => Preserve::All,
        PreserveArg::Mode => Preserve::Mode,
        PreserveArg::None => Preserve::None,
    }
}

fn warn_skipped(paths: &[PathBuf]) {
    for path in paths {
        eprintln!("pdh: skipped existing destination: {}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_options_map_to_core() {
        assert_eq!(preserve(PreserveArg::All), Preserve::All);
        assert_eq!(preserve(PreserveArg::Mode), Preserve::Mode);
        assert_eq!(preserve(PreserveArg::None), Preserve::None);
    }
}
