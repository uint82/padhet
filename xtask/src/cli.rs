use std::path::PathBuf;

use thiserror::Error;

pub const USAGE: &str = "\
Usage:
  cargo xtask corpus list
  cargo xtask corpus fetch [--corpus NAME]...
  cargo xtask corpus verify [--corpus NAME]...
  cargo xtask bench [--corpus NAME]... [--tool NAME]... [--runs N] [--warmup N] [--json PATH]
  cargo xtask gap [--corpus NAME]... [--runs N] [--warmup N] [--json PATH]
  cargo xtask --help
";

const DEFAULT_RUNS: u32 = 3;
const DEFAULT_WARMUP: u32 = 1;
const DEFAULT_GAP_RUNS: u32 = 1;
const DEFAULT_GAP_WARMUP: u32 = 0;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    CorpusList,
    CorpusFetch {
        names: Vec<String>,
    },
    CorpusVerify {
        names: Vec<String>,
    },
    Bench {
        corpora: Vec<String>,
        tools: Vec<String>,
        runs: u32,
        warmup: u32,
        json: Option<PathBuf>,
    },
    Gap {
        corpora: Vec<String>,
        runs: u32,
        warmup: u32,
        json: Option<PathBuf>,
    },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UsageError {
    #[error("missing command; run `cargo xtask --help`")]
    MissingCommand,
    #[error("missing subcommand; run `cargo xtask --help`")]
    MissingSubcommand,
    #[error("unknown command `{0}`; run `cargo xtask --help`")]
    UnknownCommand(String),
    #[error("unexpected argument `{0}`")]
    UnexpectedArgument(String),
    #[error("missing value for `{0}`")]
    MissingValue(&'static str),
    #[error("invalid value `{value}` for `{flag}`")]
    InvalidValue { flag: &'static str, value: String },
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, UsageError> {
    let mut args = args.into_iter();
    let command = args.next().ok_or(UsageError::MissingCommand)?;
    match command.as_str() {
        "--help" | "-h" => Ok(Command::Help),
        "corpus" => parse_corpus(args),
        "bench" => parse_bench(args),
        "gap" => parse_gap(args),
        other => Err(UsageError::UnknownCommand(other.to_owned())),
    }
}

fn parse_corpus(mut args: impl Iterator<Item = String>) -> Result<Command, UsageError> {
    let subcommand = args.next().ok_or(UsageError::MissingSubcommand)?;
    match subcommand.as_str() {
        "list" => {
            reject_extra(args)?;
            Ok(Command::CorpusList)
        }
        "fetch" => Ok(Command::CorpusFetch {
            names: parse_names(args)?,
        }),
        "verify" => Ok(Command::CorpusVerify {
            names: parse_names(args)?,
        }),
        "--help" | "-h" => Ok(Command::Help),
        other => Err(UsageError::UnknownCommand(format!("corpus {other}"))),
    }
}

fn parse_bench(mut args: impl Iterator<Item = String>) -> Result<Command, UsageError> {
    let mut corpora = Vec::new();
    let mut tools = Vec::new();
    let mut runs = DEFAULT_RUNS;
    let mut warmup = DEFAULT_WARMUP;
    let mut json = None;

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--corpus" => corpora.push(args.next().ok_or(UsageError::MissingValue("--corpus"))?),
            "--tool" => tools.push(args.next().ok_or(UsageError::MissingValue("--tool"))?),
            "--runs" => runs = parse_count(&mut args, "--runs", 1)?,
            "--warmup" => warmup = parse_count(&mut args, "--warmup", 0)?,
            "--json" => {
                json = Some(PathBuf::from(
                    args.next().ok_or(UsageError::MissingValue("--json"))?,
                ));
            }
            other => return Err(UsageError::UnexpectedArgument(other.to_owned())),
        }
    }

    Ok(Command::Bench {
        corpora,
        tools,
        runs,
        warmup,
        json,
    })
}

fn parse_gap(mut args: impl Iterator<Item = String>) -> Result<Command, UsageError> {
    let mut corpora = Vec::new();
    let mut runs = DEFAULT_GAP_RUNS;
    let mut warmup = DEFAULT_GAP_WARMUP;
    let mut json = None;

    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--corpus" => corpora.push(args.next().ok_or(UsageError::MissingValue("--corpus"))?),
            "--runs" => runs = parse_count(&mut args, "--runs", 1)?,
            "--warmup" => warmup = parse_count(&mut args, "--warmup", 0)?,
            "--json" => {
                json = Some(PathBuf::from(
                    args.next().ok_or(UsageError::MissingValue("--json"))?,
                ));
            }
            other => return Err(UsageError::UnexpectedArgument(other.to_owned())),
        }
    }

    Ok(Command::Gap {
        corpora,
        runs,
        warmup,
        json,
    })
}

fn parse_count(
    args: &mut impl Iterator<Item = String>,
    flag: &'static str,
    minimum: u32,
) -> Result<u32, UsageError> {
    let value = args.next().ok_or(UsageError::MissingValue(flag))?;
    let count = value.parse::<u32>().map_err(|_| UsageError::InvalidValue {
        flag,
        value: value.clone(),
    })?;
    if count < minimum {
        return Err(UsageError::InvalidValue { flag, value });
    }
    Ok(count)
}

fn parse_names(mut args: impl Iterator<Item = String>) -> Result<Vec<String>, UsageError> {
    let mut names = Vec::new();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--corpus" => {
                let name = args.next().ok_or(UsageError::MissingValue("--corpus"))?;
                names.push(name);
            }
            other => return Err(UsageError::UnexpectedArgument(other.to_owned())),
        }
    }
    Ok(names)
}

fn reject_extra(mut args: impl Iterator<Item = String>) -> Result<(), UsageError> {
    match args.next() {
        Some(extra) => Err(UsageError::UnexpectedArgument(extra)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
