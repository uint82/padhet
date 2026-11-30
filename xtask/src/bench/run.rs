use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::error::{BenchError, Phase};
use super::usage;
use super::{COMPRESSED_NAME, Measurement, remove_if_exists, verify};
use crate::tool::{Command, Input, Output, Tool};

pub(super) struct Run<'a> {
    pub(super) tool: &'a Tool,
    pub(super) input: &'a Path,
    pub(super) input_bytes: u64,
    pub(super) temp: &'a Path,
}

impl Run<'_> {
    pub(super) fn once(&self) -> Result<Measurement, BenchError> {
        // 7z appends `.7z` when the output path has no extension.
        let compressed = self.temp.join(COMPRESSED_NAME);
        let decompressed = self.temp.join("decompressed");
        prepare_output(self.tool.compress.output, &compressed)?;
        prepare_output(self.tool.decompress.output, &decompressed)?;

        let compress = self.execute(
            &self.tool.compress,
            self.input,
            &compressed,
            Phase::Compress,
        )?;
        let decompress = self.execute(
            &self.tool.decompress,
            &compressed,
            &decompressed,
            Phase::Decompress,
        )?;
        let compressed_bytes = fs::metadata(&compressed)
            .map_err(|source| BenchError::Io {
                path: compressed.clone(),
                source,
            })?
            .len();

        if self.input_bytes > 0 && compressed_bytes == 0 {
            return Err(BenchError::EmptyArchive {
                tool: self.tool.name.to_owned(),
                file: self.input.display().to_string(),
            });
        }
        let restored = decompressed_path(&self.tool.decompress, self.input, &decompressed);
        verify(self.tool, self.input, &restored)?;

        Ok(Measurement {
            input_bytes: self.input_bytes,
            compressed_bytes,
            compress: compress.elapsed,
            decompress: decompress.elapsed,
            compress_peak_memory_bytes: compress.peak_memory_bytes,
            decompress_peak_memory_bytes: decompress.peak_memory_bytes,
        })
    }

    fn execute(
        &self,
        command: &Command,
        input: &Path,
        output: &Path,
        phase: Phase,
    ) -> Result<PhaseRun, BenchError> {
        let start = Instant::now();
        let mut process = build_process(command, input, output, self.tool.block_size)?;
        let mut child = process.spawn().map_err(|source| BenchError::Spawn {
            tool: self.tool.name.to_owned(),
            phase,
            source,
        })?;
        let stderr = child.stderr.take().map(read_stderr);
        let usage = usage::wait(&mut child).map_err(|source| BenchError::Wait {
            tool: self.tool.name.to_owned(),
            phase,
            source,
        })?;
        let elapsed = start.elapsed();
        let stderr = stderr
            .map(|handle| join_stderr(handle, self.tool.name, phase))
            .transpose()?
            .unwrap_or_default();

        if usage.status.success() {
            Ok(PhaseRun {
                elapsed,
                peak_memory_bytes: usage.peak_memory_bytes,
            })
        } else {
            Err(BenchError::Failed {
                tool: self.tool.name.to_owned(),
                phase,
                status: usage.status,
                stderr: String::from_utf8_lossy(&stderr).trim().to_owned(),
            })
        }
    }
}

struct PhaseRun {
    elapsed: Duration,
    peak_memory_bytes: Option<u64>,
}

fn read_stderr(mut stderr: std::process::ChildStderr) -> thread::JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).map(|_| bytes)
    })
}

fn join_stderr(
    handle: thread::JoinHandle<io::Result<Vec<u8>>>,
    tool: &str,
    phase: Phase,
) -> Result<Vec<u8>, BenchError> {
    handle
        .join()
        .map_err(|_| io::Error::other("stderr reader panicked"))
        .and_then(|result| result)
        .map_err(|source| BenchError::Stderr {
            tool: tool.to_owned(),
            phase,
            source,
        })
}

fn prepare_output(output: Output, path: &Path) -> Result<(), BenchError> {
    remove_if_exists(path)?;
    if output == Output::Directory {
        fs::create_dir(path).map_err(|source| BenchError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    }
    Ok(())
}

pub(super) fn decompressed_path(command: &Command, input: &Path, output: &Path) -> PathBuf {
    match command.output {
        Output::File | Output::Stdout => output.to_path_buf(),
        Output::Directory => {
            let name = input
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            output.join(name)
        }
    }
}

pub(super) fn build_process(
    command: &Command,
    input: &Path,
    output: &Path,
    block_size: Option<u32>,
) -> Result<ProcessCommand, BenchError> {
    let input_name = input.file_name().ok_or_else(|| BenchError::Io {
        path: input.to_path_buf(),
        source: io::Error::new(io::ErrorKind::InvalidInput, "input has no file name"),
    })?;
    let input_name = input_name.to_string_lossy();
    let output_name = output.to_string_lossy();
    let block_size = block_size.map(|value| value.to_string());
    let mut process = ProcessCommand::new(command.program.as_ref());

    for argument in command.args {
        let mut argument = argument
            .replace("{in}", &input_name)
            .replace("{out}", &output_name);
        if let Some(block_size) = &block_size {
            argument = argument.replace("{block_size}", block_size);
        }
        process.arg(argument);
    }

    // Run from the input directory so `{in}` stays a bare file name and
    // archives do not record where the corpus happens to live.
    process.current_dir(input.parent().unwrap_or_else(|| Path::new(".")));
    process.stdin(open_stdin(command.input, input)?);
    process.stdout(open_stdout(command.output, output)?);
    process.stderr(Stdio::piped());
    Ok(process)
}

fn open_stdin(input: Input, path: &Path) -> Result<Stdio, BenchError> {
    match input {
        Input::File => Ok(Stdio::null()),
        Input::Stdin => {
            let file = File::open(path).map_err(|source| BenchError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            Ok(Stdio::from(file))
        }
    }
}

fn open_stdout(output: Output, path: &Path) -> Result<Stdio, BenchError> {
    match output {
        Output::File | Output::Directory => Ok(Stdio::null()),
        Output::Stdout => {
            // Write straight to the output file so the write is timed, just
            // like a tool that takes an output path.
            let file = File::create(path).map_err(|source| BenchError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            Ok(Stdio::from(file))
        }
    }
}
