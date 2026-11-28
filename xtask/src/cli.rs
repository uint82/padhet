use thiserror::Error;

pub const USAGE: &str = "\
Usage:
  cargo xtask corpus list
  cargo xtask corpus fetch [--corpus NAME]...
  cargo xtask corpus verify [--corpus NAME]...
  cargo xtask --help
";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    CorpusList,
    CorpusFetch { names: Vec<String> },
    CorpusVerify { names: Vec<String> },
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
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, UsageError> {
    let mut args = args.into_iter();
    let command = args.next().ok_or(UsageError::MissingCommand)?;
    match command.as_str() {
        "--help" | "-h" => Ok(Command::Help),
        "corpus" => parse_corpus(args),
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
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Command, UsageError> {
        parse(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn help_is_a_command() {
        assert_eq!(parse_args(&["--help"]), Ok(Command::Help));
    }

    #[test]
    fn short_help_is_a_command() {
        assert_eq!(parse_args(&["-h"]), Ok(Command::Help));
    }

    #[test]
    fn corpus_list_is_a_command() {
        assert_eq!(parse_args(&["corpus", "list"]), Ok(Command::CorpusList));
    }

    #[test]
    fn corpus_fetch_is_a_command() {
        assert_eq!(
            parse_args(&["corpus", "fetch"]),
            Ok(Command::CorpusFetch { names: vec![] })
        );
    }

    #[test]
    fn corpus_fetch_accepts_names() {
        assert_eq!(
            parse_args(&["corpus", "fetch", "--corpus", "silesia"]),
            Ok(Command::CorpusFetch {
                names: vec!["silesia".to_owned()]
            })
        );
    }

    #[test]
    fn corpus_verify_accepts_names() {
        assert_eq!(
            parse_args(&["corpus", "verify", "--corpus", "silesia"]),
            Ok(Command::CorpusVerify {
                names: vec!["silesia".to_owned()]
            })
        );
    }

    #[test]
    fn missing_corpus_value_is_an_error() {
        assert_eq!(
            parse_args(&["corpus", "fetch", "--corpus"]),
            Err(UsageError::MissingValue("--corpus"))
        );
    }

    #[test]
    fn no_arguments_is_an_error() {
        assert_eq!(parse_args(&[]), Err(UsageError::MissingCommand));
    }

    #[test]
    fn unknown_command_is_an_error() {
        assert_eq!(
            parse_args(&["bench"]),
            Err(UsageError::UnknownCommand("bench".to_owned()))
        );
    }

    #[test]
    fn missing_subcommand_is_an_error() {
        assert_eq!(parse_args(&["corpus"]), Err(UsageError::MissingSubcommand));
    }

    #[test]
    fn unknown_subcommand_is_an_error() {
        assert_eq!(
            parse_args(&["corpus", "nope"]),
            Err(UsageError::UnknownCommand("corpus nope".to_owned()))
        );
    }

    #[test]
    fn extra_list_argument_is_an_error() {
        assert_eq!(
            parse_args(&["corpus", "list", "extra"]),
            Err(UsageError::UnexpectedArgument("extra".to_owned()))
        );
    }

    #[test]
    fn unexpected_fetch_argument_is_an_error() {
        assert_eq!(
            parse_args(&["corpus", "fetch", "extra"]),
            Err(UsageError::UnexpectedArgument("extra".to_owned()))
        );
    }
}
