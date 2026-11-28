use thiserror::Error;

pub const USAGE: &str = "\
Usage:
  cargo xtask corpus list
  cargo xtask --help
";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    CorpusList,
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
        "--help" | "-h" => Ok(Command::Help),
        other => Err(UsageError::UnknownCommand(format!("corpus {other}"))),
    }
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
            parse_args(&["corpus", "fetch"]),
            Err(UsageError::UnknownCommand("corpus fetch".to_owned()))
        );
    }

    #[test]
    fn extra_argument_is_an_error() {
        assert_eq!(
            parse_args(&["corpus", "list", "extra"]),
            Err(UsageError::UnexpectedArgument("extra".to_owned()))
        );
    }
}
