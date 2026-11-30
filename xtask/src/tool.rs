use std::borrow::Cow;
use std::io;
use std::path::Path;
use std::process;

use serde::Serialize;
use thiserror::Error;

mod list;
pub(crate) use list::pdh_tool;

#[derive(Debug, Clone)]
pub struct Tool {
    pub name: &'static str,
    pub version: &'static [&'static str],
    pub compress: Command,
    pub decompress: Command,
    pub block_size: Option<u32>,
    pub history: History,
}

/// A process invocation. `{in}` is the input file name and `{out}` is the
/// absolute output path; both are replaced before the process starts.
#[derive(Debug, Clone)]
pub struct Command {
    pub program: Cow<'static, str>,
    pub args: &'static [&'static str],
    pub input: Input,
    pub output: Output,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    File,
    Stdin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    File,
    Directory,
    Stdout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum History {
    ResetsPerBlock,
    CrossesBlocks,
    SingleStream,
}

impl History {
    pub fn label(self) -> &'static str {
        match self {
            Self::ResetsPerBlock => "resets per block",
            Self::CrossesBlocks => "crosses blocks",
            Self::SingleStream => "single stream",
        }
    }
}

impl Command {
    pub fn display(&self) -> String {
        std::iter::once(self.program.as_ref())
            .chain(self.args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub fn select(requested: &[String], pdh: &Path) -> Result<Vec<(Tool, String)>, ToolError> {
    let tools = list::tools(pdh);
    for name in requested {
        if !tools.iter().any(|tool| tool.name == name) {
            return Err(ToolError::Unknown(name.clone()));
        }
    }

    let use_all = requested.is_empty();
    let mut selected = Vec::new();
    for tool in &tools {
        if !use_all && !requested.iter().any(|name| name == tool.name) {
            continue;
        }
        match version(tool) {
            Ok(version) => selected.push((tool.clone(), version)),
            Err(ToolError::Missing { .. }) if use_all => {
                eprintln!("warning: tool `{}` is not installed; skipping", tool.name);
            }
            Err(error) => return Err(error),
        }
    }

    if selected.is_empty() {
        return Err(ToolError::NoTools);
    }
    Ok(selected)
}

fn version(tool: &Tool) -> Result<String, ToolError> {
    let output = process::Command::new(tool.compress.program.as_ref())
        .args(tool.version)
        .output()
        .map_err(|source| match source.kind() {
            io::ErrorKind::NotFound => ToolError::Missing {
                tool: tool.name.to_owned(),
            },
            _ => ToolError::Version {
                tool: tool.name.to_owned(),
                source,
            },
        })?;
    if !output.status.success() {
        return Err(ToolError::VersionStatus {
            tool: tool.name.to_owned(),
            status: output.status,
        });
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let line = first_nonempty_line(&text).ok_or_else(|| ToolError::EmptyVersion {
        tool: tool.name.to_owned(),
    })?;
    Ok(line.to_owned())
}

fn first_nonempty_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
}

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("unknown tool `{0}`")]
    Unknown(String),
    #[error("tool `{tool}` is not installed")]
    Missing { tool: String },
    #[error("tool `{tool}` version check could not run: {source}")]
    Version { tool: String, source: io::Error },
    #[error("tool `{tool}` version check failed with {status}")]
    VersionStatus {
        tool: String,
        status: process::ExitStatus,
    },
    #[error("tool `{tool}` reported no version")]
    EmptyVersion { tool: String },
    #[error("no benchmark tools are installed")]
    NoTools,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_names_are_unique() {
        let mut names = std::collections::HashSet::new();
        for tool in list::tools(Path::new("pdh")) {
            assert!(names.insert(tool.name));
        }
    }

    #[test]
    fn commands_match_their_io_placeholders() {
        for tool in list::tools(Path::new("pdh")) {
            for command in [&tool.compress, &tool.decompress] {
                let has_input = command.args.iter().any(|arg| arg.contains("{in}"));
                let has_output = command.args.iter().any(|arg| arg.contains("{out}"));
                assert_eq!(
                    has_input,
                    command.input == Input::File,
                    "{} input placeholder",
                    tool.name
                );
                assert_eq!(
                    has_output,
                    matches!(command.output, Output::File | Output::Directory),
                    "{} output placeholder",
                    tool.name
                );
            }
        }
    }

    #[test]
    fn unknown_tool_is_rejected() {
        assert!(matches!(
            select(&["nope".to_owned()], Path::new("pdh")),
            Err(ToolError::Unknown(name)) if name == "nope"
        ));
    }

    #[test]
    fn first_nonempty_line_skips_blank_lines() {
        assert_eq!(
            first_nonempty_line("\n  \n  zstd 1.0\nmore"),
            Some("zstd 1.0")
        );
    }

    #[test]
    fn first_nonempty_line_of_blank_text_is_none() {
        assert_eq!(first_nonempty_line(" \n\t"), None);
    }

    #[test]
    fn command_display_joins_program_and_args() {
        let command = Command {
            program: Cow::Borrowed("zstd"),
            args: &["-1", "-o", "{out}"],
            input: Input::File,
            output: Output::File,
        };
        assert_eq!(command.display(), "zstd -1 -o {out}");
    }

    #[test]
    fn history_labels_describe_their_behavior() {
        assert_eq!(History::ResetsPerBlock.label(), "resets per block");
        assert_eq!(History::CrossesBlocks.label(), "crosses blocks");
        assert_eq!(History::SingleStream.label(), "single stream");
    }
}
