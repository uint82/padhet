use std::borrow::Cow;
use std::path::Path;

use super::{Command, History, Input, Output, Tool};

const PDH_BLOCK_SIZE: u32 = 8 * 1024 * 1024;
const PDH_ARGS: &[&str] = &[
    "create",
    "--mode",
    "balanced",
    "--block-size",
    "{block_size}",
    "{out}",
    "{in}",
];

const TOOLS: &[Tool] = &[
    Tool {
        name: "zstd-1",
        version: &["--version"],
        compress: Command {
            program: Cow::Borrowed("zstd"),
            args: &["-1", "-q", "-f", "-o", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
        decompress: Command {
            program: Cow::Borrowed("zstd"),
            args: &["-d", "-q", "-f", "-o", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
        block_size: None,
        history: History::CrossesBlocks,
    },
    Tool {
        name: "zstd-19",
        version: &["--version"],
        compress: Command {
            program: Cow::Borrowed("zstd"),
            args: &["-19", "-T1", "-q", "-f", "-o", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
        decompress: Command {
            program: Cow::Borrowed("zstd"),
            args: &["-d", "-q", "-f", "-o", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
        block_size: None,
        history: History::CrossesBlocks,
    },
    Tool {
        name: "gzip-9",
        version: &["--version"],
        compress: Command {
            program: Cow::Borrowed("gzip"),
            args: &["-9", "-c"],
            input: Input::Stdin,
            output: Output::Stdout,
        },
        decompress: Command {
            program: Cow::Borrowed("gzip"),
            args: &["-d", "-c"],
            input: Input::Stdin,
            output: Output::Stdout,
        },
        block_size: None,
        history: History::SingleStream,
    },
    Tool {
        name: "xz-9e",
        version: &["--version"],
        compress: Command {
            program: Cow::Borrowed("xz"),
            args: &["-9e", "-T1", "-c"],
            input: Input::Stdin,
            output: Output::Stdout,
        },
        decompress: Command {
            program: Cow::Borrowed("xz"),
            args: &["-d", "-c"],
            input: Input::Stdin,
            output: Output::Stdout,
        },
        block_size: None,
        history: History::SingleStream,
    },
    Tool {
        name: "7z-9",
        version: &["i"],
        compress: Command {
            program: Cow::Borrowed("7z"),
            args: &["a", "-t7z", "-mx=9", "-mmt=1", "-bd", "-y", "{out}", "{in}"],
            input: Input::File,
            output: Output::File,
        },
        decompress: Command {
            program: Cow::Borrowed("7z"),
            args: &["e", "-so", "-bd", "-y", "{in}"],
            input: Input::File,
            output: Output::Stdout,
        },
        block_size: None,
        history: History::SingleStream,
    },
];

pub(super) fn tools(pdh: &Path) -> Vec<Tool> {
    let mut tools = TOOLS.to_vec();
    tools.push(pdh_tool(pdh, PDH_BLOCK_SIZE));
    tools
}

pub(crate) fn pdh_tool(program: &Path, block_size: u32) -> Tool {
    let program: Cow<'static, str> = Cow::Owned(program.to_string_lossy().into_owned());
    Tool {
        name: "pdh",
        version: &["--version"],
        compress: Command {
            program: program.clone(),
            args: PDH_ARGS,
            input: Input::File,
            output: Output::File,
        },
        decompress: Command {
            program,
            args: &["extract", "-C", "{out}", "{in}"],
            input: Input::File,
            output: Output::Directory,
        },
        block_size: Some(block_size),
        history: History::ResetsPerBlock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdh_runs_create_and_extracts_to_a_directory() {
        let tool = pdh_tool(Path::new("/opt/pdh"), PDH_BLOCK_SIZE);
        assert_eq!(
            tool.compress.display(),
            "/opt/pdh create --mode balanced --block-size {block_size} {out} {in}"
        );
        assert_eq!(tool.decompress.display(), "/opt/pdh extract -C {out} {in}");
        assert_eq!(tool.decompress.output, Output::Directory);
    }

    #[test]
    fn pdh_reports_the_default_block_size() {
        let tool = pdh_tool(Path::new("pdh"), PDH_BLOCK_SIZE);
        assert_eq!(tool.block_size, Some(8 * 1024 * 1024));
        assert_eq!(tool.history, History::ResetsPerBlock);
    }

    #[test]
    fn pdh_accepts_a_custom_block_size() {
        let tool = pdh_tool(Path::new("pdh"), 64 * 1024 * 1024);
        assert_eq!(tool.block_size, Some(64 * 1024 * 1024));
        assert!(
            tool.compress
                .display()
                .contains("--block-size {block_size}")
        );
    }

    #[test]
    fn external_tools_have_no_padhet_block_size() {
        for tool in TOOLS {
            assert_eq!(tool.block_size, None);
        }
    }

    #[test]
    fn pdh_is_the_last_tool() {
        let tools = tools(Path::new("pdh"));
        assert_eq!(tools.last().map(|tool| tool.name), Some("pdh"));
    }
}
