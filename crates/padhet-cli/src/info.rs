//! Archive summary.
//!
//! Info reports what the header and index say about an archive. Data blocks
//! stay untouched, so this is a metadata check, not an integrity test.

use std::fs::File;
use std::io::{self, BufWriter, Write};

use padhet_core::Codec;
use padhet_core::format::{ArchiveHeader, Entry, RandomAccessReader};

use crate::cli::ArchiveArgs;
use crate::error::CliError;
use crate::timestamp::format_mtime;

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
const UUID_HYPHENS: [usize; 4] = [4, 6, 8, 10];

#[cfg(test)]
mod tests;

struct Summary {
    archive_id: [u8; 16],
    created_unix_ms: i64,
    block_size: u32,
    codec: Option<Codec>,
    filter: u8,
    level: u8,
    metadata_version: u8,
    index_codec: u8,
    entry_count: usize,
    total_size: u64,
}

/// Writes the archive header fields and statistics to stdout.
pub fn run(args: ArchiveArgs) -> Result<(), CliError> {
    let file = File::open(&args.archive)?;
    let reader = RandomAccessReader::new(file)?;
    let summary = summarize(reader.header(), reader.entries())?;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    write_summary(&summary, &mut out)?;
    out.flush()?;
    Ok(())
}

fn summarize(header: &ArchiveHeader, entries: &[Entry]) -> Result<Summary, CliError> {
    Ok(Summary {
        archive_id: header.archive_id,
        created_unix_ms: header.created_unix_ms,
        block_size: header.block_size,
        codec: header.default_codec,
        filter: header.default_filter,
        level: header.default_level,
        metadata_version: header.metadata_version,
        index_codec: header.index_codec,
        entry_count: entries.len(),
        total_size: total_size(entries)?,
    })
}

fn total_size(entries: &[Entry]) -> Result<u64, CliError> {
    entries
        .iter()
        .try_fold(0u64, |total, entry| total.checked_add(entry.size))
        .ok_or_else(|| CliError::General("total entry size overflows u64".into()))
}

fn write_summary<W: Write>(summary: &Summary, out: &mut W) -> io::Result<()> {
    writeln!(out, "archive id: {}", format_uuid(&summary.archive_id))?;
    writeln!(out, "created: {}", format_mtime(summary.created_unix_ms))?;
    writeln!(out, "block size: {} bytes", summary.block_size)?;
    writeln!(out, "default codec: {}", codec_name(summary.codec))?;
    writeln!(out, "default filter: {}", filter_name(summary.filter))?;
    writeln!(out, "default level: {}", summary.level)?;
    writeln!(out, "metadata version: {}", summary.metadata_version)?;
    writeln!(
        out,
        "index codec: {}",
        index_codec_name(summary.index_codec)
    )?;
    writeln!(out, "entries: {}", summary.entry_count)?;
    writeln!(out, "total size: {} bytes", summary.total_size)?;
    Ok(())
}

fn format_uuid(id: &[u8; 16]) -> String {
    let mut text = String::with_capacity(36);
    for (index, byte) in id.iter().copied().enumerate() {
        if UUID_HYPHENS.contains(&index) {
            text.push('-');
        }
        text.push(HEX_DIGITS[(byte >> 4) as usize] as char);
        text.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
    }
    text
}

fn codec_name(codec: Option<Codec>) -> &'static str {
    match codec {
        Some(Codec::Store) => "store",
        Some(Codec::Fast) => "fast",
        Some(Codec::Balanced) => "balanced",
        _ => "unknown",
    }
}

fn filter_name(id: u8) -> &'static str {
    match id {
        0 => "none",
        1 => "x86_bcj",
        2 => "delta",
        _ => "unknown",
    }
}

fn index_codec_name(id: u8) -> &'static str {
    match id {
        0 => "store",
        1 => "fast",
        2 => "balanced",
        3 => "max",
        _ => "unknown",
    }
}
