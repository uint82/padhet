//! Command line entry point.
//!
//! stdout carries data and stderr carries diagnostics. Clap owns help,
//! version, and usage errors so those rules hold before a command runs.

mod cli;
mod create;
mod error;
mod extract;
mod info;
mod list;
mod test;
mod timestamp;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::{Cli, Command};
use crate::error::CliError;

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => error.exit(),
    };
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report(error),
    }
}

fn run(cli: Cli) -> Result<(), CliError> {
    match cli.command {
        Command::Create(args) => create::run(args),
        Command::Extract(args) => extract::run(args),
        Command::List(args) => list::run(args),
        Command::Test(args) => test::run(args),
        Command::Info(args) => info::run(args),
    }
}

fn report(error: CliError) -> ExitCode {
    eprintln!("pdh: {error}");
    ExitCode::from(error.exit_code().as_u8())
}
