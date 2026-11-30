use serde::Serialize;

use crate::hardware::Hardware;

#[derive(Debug, Serialize)]
pub struct Context {
    pub command_line: String,
    pub hardware: Hardware,
}

impl Context {
    pub fn current() -> Self {
        Self {
            command_line: command_line(std::env::args()),
            hardware: Hardware::detect(),
        }
    }
}

fn command_line(args: impl IntoIterator<Item = String>) -> String {
    args.into_iter()
        .map(|argument| shell_quote(&argument))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_quote(argument: &str) -> String {
    if argument.is_empty() {
        return "''".to_owned();
    }
    if argument
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "-_./:=@%+".contains(character))
    {
        return argument.to_owned();
    }
    format!("'{}'", argument.replace('\'', "'\"'\"'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_joins_plain_arguments() {
        let args = vec!["xtask".to_owned(), "bench".to_owned()];
        assert_eq!(command_line(args), "xtask bench");
    }

    #[test]
    fn command_line_quotes_arguments_with_spaces() {
        let args = vec!["xtask".to_owned(), "two words".to_owned()];
        assert_eq!(command_line(args), "xtask 'two words'");
    }

    #[test]
    fn shell_quote_escapes_single_quotes() {
        assert_eq!(shell_quote("it's"), "'it'\"'\"'s'");
    }

    #[test]
    fn shell_quote_keeps_an_empty_argument_visible() {
        assert_eq!(shell_quote(""), "''");
    }
}
