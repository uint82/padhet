use std::path::PathBuf;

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
fn bench_is_a_command() {
    assert_eq!(
        parse_args(&["bench"]),
        Ok(Command::Bench {
            corpora: vec![],
            tools: vec![],
            runs: DEFAULT_RUNS,
            warmup: DEFAULT_WARMUP,
            json: None,
        })
    );
}

#[test]
fn bench_accepts_corpora_and_tools() {
    assert_eq!(
        parse_args(&["bench", "--corpus", "silesia", "--tool", "zstd-1"]),
        Ok(Command::Bench {
            corpora: vec!["silesia".to_owned()],
            tools: vec!["zstd-1".to_owned()],
            runs: DEFAULT_RUNS,
            warmup: DEFAULT_WARMUP,
            json: None,
        })
    );
}

#[test]
fn bench_accepts_runs_and_warmup() {
    assert_eq!(
        parse_args(&["bench", "--runs", "5", "--warmup", "0"]),
        Ok(Command::Bench {
            corpora: vec![],
            tools: vec![],
            runs: 5,
            warmup: 0,
            json: None,
        })
    );
}

#[test]
fn bench_accepts_a_json_path() {
    assert_eq!(
        parse_args(&["bench", "--json", "report.json"]),
        Ok(Command::Bench {
            corpora: vec![],
            tools: vec![],
            runs: DEFAULT_RUNS,
            warmup: DEFAULT_WARMUP,
            json: Some(PathBuf::from("report.json")),
        })
    );
}

#[test]
fn bench_rejects_zero_runs() {
    assert_eq!(
        parse_args(&["bench", "--runs", "0"]),
        Err(UsageError::InvalidValue {
            flag: "--runs",
            value: "0".to_owned(),
        })
    );
}

#[test]
fn bench_rejects_a_bad_number() {
    assert_eq!(
        parse_args(&["bench", "--warmup", "many"]),
        Err(UsageError::InvalidValue {
            flag: "--warmup",
            value: "many".to_owned(),
        })
    );
}

#[test]
fn bench_help_is_a_command() {
    assert_eq!(parse_args(&["bench", "--help"]), Ok(Command::Help));
}

#[test]
fn missing_bench_value_is_an_error() {
    assert_eq!(
        parse_args(&["bench", "--json"]),
        Err(UsageError::MissingValue("--json"))
    );
}

#[test]
fn unexpected_bench_argument_is_an_error() {
    assert_eq!(
        parse_args(&["bench", "extra"]),
        Err(UsageError::UnexpectedArgument("extra".to_owned()))
    );
}

#[test]
fn gap_is_a_command() {
    assert_eq!(
        parse_args(&["gap"]),
        Ok(Command::Gap {
            corpora: vec![],
            runs: DEFAULT_GAP_RUNS,
            warmup: DEFAULT_GAP_WARMUP,
            json: None,
        })
    );
}

#[test]
fn gap_accepts_corpora_runs_warmup_and_json() {
    assert_eq!(
        parse_args(&[
            "gap", "--corpus", "enwik8", "--runs", "2", "--warmup", "1", "--json", "gap.json",
        ]),
        Ok(Command::Gap {
            corpora: vec!["enwik8".to_owned()],
            runs: 2,
            warmup: 1,
            json: Some(PathBuf::from("gap.json")),
        })
    );
}

#[test]
fn gap_rejects_zero_runs() {
    assert_eq!(
        parse_args(&["gap", "--runs", "0"]),
        Err(UsageError::InvalidValue {
            flag: "--runs",
            value: "0".to_owned(),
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
        parse_args(&["nope"]),
        Err(UsageError::UnknownCommand("nope".to_owned()))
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
