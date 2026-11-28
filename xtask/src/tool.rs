use std::io;
use std::process;

use thiserror::Error;

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "zstd-1",
        version: &["--version"],
        compress: Command {
            program: "zstd",
            args: &["-1", "-q", "-f", "-o", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
        decompress: Command {
            program: "zstd",
            args: &["-d", "-q", "-f", "-o", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
    },
    Tool {
        name: "zstd-19",
        version: &["--version"],
        compress: Command {
            program: "zstd",
            args: &["-19", "-T1", "-q", "-f", "-o", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
        decompress: Command {
            program: "zstd",
            args: &["-d", "-q", "-f", "-o", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
    },
    Tool {
        name: "gzip-9",
        version: &["--version"],
        compress: Command {
            program: "gzip",
            args: &["-9", "-c"],
            input: Input::Stdin,
            output: Output::Stdout,
        },
        decompress: Command {
            program: "gzip",
            args: &["-d", "-c"],
            input: Input::Stdin,
            output: Output::Stdout,
        },
    },
    Tool {
        name: "xz-9e",
        version: &["--version"],
        compress: Command {
            program: "xz",
            args: &["-9e", "-T1", "-c"],
            input: Input::Stdin,
            output: Output::Stdout,
        },
        decompress: Command {
            program: "xz",
            args: &["-d", "-c"],
            input: Input::Stdin,
            output: Output::Stdout,
        },
    },
    Tool {
        name: "7z-9",
        version: &["i"],
        compress: Command {
            program: "7z",
            args: &["a", "-t7z", "-mx=9", "-mmt=1", "-bd", "-y", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
        decompress: Command {
            program: "7z",
            args: &["e", "-so", "-bd", "-y", "{in}"],
            input: Input::File,
            output: Output::Stdout,
        },
    },
];

#[derive(Debug)]
pub struct Tool {
    pub name: &'static str,
    pub version: &'static [&'static str],
    pub compress: Command,
    pub decompress: Command,
}

/// A process invocation. `{in}` is the input file name and `{out}` is the
/// absolute output path; both are replaced before the process starts.
#[derive(Debug)]
pub struct Command {
    pub program: &'static str,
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
    Stdout,
}

impl Command {
    pub fn display(&self) -> String {
        std::iter::once(self.program)
            .chain(self.args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub fn select(requested: &[String]) -> Result<Vec<(&'static Tool, String)>, ToolError> {
    for name in requested {
        if !TOOLS.iter().any(|tool| tool.name == name) {
            return Err(ToolError::Unknown(name.clone()));
        }
    }

    let use_all = requested.is_empty();
    let mut selected = Vec::new();
    for tool in TOOLS {
        if !use_all && !requested.iter().any(|name| name == tool.name) {
            continue;
        }
        match version(tool) {
            Ok(version) => selected.push((tool, version)),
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
    let output = process::Command::new(tool.compress.program)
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
        for tool in TOOLS {
            assert!(names.insert(tool.name));
        }
    }

    #[test]
    fn commands_match_their_io_placeholders() {
        for tool in TOOLS {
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
                    command.output == Output::File,
                    "{} output placeholder",
                    tool.name
                );
            }
        }
    }

    #[test]
    fn unknown_tool_is_rejected() {
        assert!(matches!(
            select(&["nope".to_owned()]),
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
            program: "zstd",
            args: &["-1", "-o", "{out}"],
            input: Input::File,
            output: Output::File,
        };
        assert_eq!(command.display(), "zstd -1 -o {out}");
    }
}
