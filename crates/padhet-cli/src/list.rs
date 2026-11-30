//! Archive listing.
//!
//! Listing reads only the header and index. Data blocks stay untouched, so
//! `pdh list` stays fast on archives full of large files.

use std::fs::File;
use std::io::{self, BufWriter, Write};

use padhet_core::format::{Entry, EntryType, RandomAccessReader, ReadError};

use crate::cli::ListArgs;
use crate::error::CliError;

const SCHEMA_VERSION: u32 = 1;
const SIZE_WIDTH: usize = 12;
const MILLIS_PER_SECOND: i64 = 1_000;
const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_DAY: i64 = 86_400;

#[cfg(test)]
mod tests;

/// Writes the archive index to stdout.
pub fn run(args: ListArgs) -> Result<(), CliError> {
    let file = File::open(&args.archive)?;
    let reader = RandomAccessReader::new(file).map_err(read_error)?;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    let render: fn(&Entry) -> String = if args.json { format_json } else { format_human };
    write_entries(reader.entries(), &mut out, render)?;
    out.flush()?;
    Ok(())
}

fn write_entries<W: Write>(
    entries: &[Entry],
    out: &mut W,
    render: fn(&Entry) -> String,
) -> io::Result<()> {
    for entry in entries {
        writeln!(out, "{}", render(entry))?;
    }
    Ok(())
}

fn format_human(entry: &Entry) -> String {
    format!(
        "{} {:>width$} {} {}",
        mode_string(entry.entry_type, entry.metadata.mode),
        entry.size,
        format_mtime(entry.metadata.mtime_ms),
        human_path(entry),
        width = SIZE_WIDTH
    )
}

fn format_json(entry: &Entry) -> String {
    let path = json_string(&entry.path);
    let kind = type_name(entry.entry_type);
    let mtime = json_string(&format_mtime(entry.metadata.mtime_ms));
    let uid = json_id(entry.metadata.uid);
    let gid = json_id(entry.metadata.gid);
    let link_target = entry
        .link_target
        .as_deref()
        .map_or_else(|| "null".to_owned(), json_string);
    format!(
        "{{\"schema\":{SCHEMA_VERSION},\"path\":{path},\"type\":\"{kind}\",\"size\":{},\"mode\":{},\"mtime\":{mtime},\"uid\":{uid},\"gid\":{gid},\"link_target\":{link_target}}}",
        entry.size, entry.metadata.mode
    )
}

fn mode_string(entry_type: EntryType, mode: u32) -> String {
    let mut text = String::with_capacity(10);
    text.push(type_char(entry_type));
    for (shift, special, special_char) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
        text.push(if mode & (0o4 << shift) != 0 { 'r' } else { '-' });
        text.push(if mode & (0o2 << shift) != 0 { 'w' } else { '-' });
        text.push(execute_char(mode, shift, special, special_char));
    }
    text
}

fn execute_char(mode: u32, shift: u32, special: u32, special_char: char) -> char {
    let executable = mode & (0o1 << shift) != 0;
    let special_set = mode & special != 0;
    match (executable, special_set) {
        (true, true) => special_char,
        (false, true) => special_char.to_ascii_uppercase(),
        (true, false) => 'x',
        (false, false) => '-',
    }
}

fn type_char(entry_type: EntryType) -> char {
    match entry_type {
        EntryType::File | EntryType::Hardlink => '-',
        EntryType::Directory => 'd',
        EntryType::Symlink => 'l',
        EntryType::Fifo => 'p',
        EntryType::Socket => 's',
        EntryType::BlockDevice => 'b',
        EntryType::CharDevice => 'c',
    }
}

fn human_path(entry: &Entry) -> String {
    let mut path = human_text(&entry.path);
    if entry.entry_type == EntryType::Directory {
        path.push('/');
    }
    if let Some(target) = &entry.link_target {
        path.push_str(" -> ");
        path.push_str(&human_text(target));
    }
    path
}

fn human_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if ch.is_control() => escaped.push_str(&format!("\\u{{{:x}}}", ch as u32)),
            ch => escaped.push(ch),
        }
    }
    escaped
}

fn format_mtime(mtime_ms: i64) -> String {
    let seconds = mtime_ms.div_euclid(MILLIS_PER_SECOND);
    let millis = mtime_ms.rem_euclid(MILLIS_PER_SECOND);
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let second_of_day = seconds.rem_euclid(SECONDS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let hour = second_of_day / SECONDS_PER_HOUR;
    let minute = second_of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE;
    let second = second_of_day % SECONDS_PER_MINUTE;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

// Howard Hinnant's civil_from_days, shifted to the Unix epoch.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year, month as u32, day as u32)
}

fn json_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('"');
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0c}' => escaped.push_str("\\f"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if ch < '\u{20}' => escaped.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => escaped.push(ch),
        }
    }
    escaped.push('"');
    escaped
}

fn json_id(id: Option<u32>) -> String {
    id.map_or_else(|| "null".to_owned(), |id| id.to_string())
}

fn type_name(entry_type: EntryType) -> &'static str {
    match entry_type {
        EntryType::File => "file",
        EntryType::Directory => "directory",
        EntryType::Symlink => "symlink",
        EntryType::Hardlink => "hardlink",
        EntryType::Fifo => "fifo",
        EntryType::Socket => "socket",
        EntryType::BlockDevice => "block_device",
        EntryType::CharDevice => "char_device",
    }
}

fn read_error(error: ReadError) -> CliError {
    let message = error.to_string();
    match error {
        ReadError::Io(error) => CliError::Io(error),
        ReadError::CrcMismatch(..) | ReadError::Decode(_) => CliError::Integrity(message),
        ReadError::UnsupportedVersion { .. } | ReadError::Unsupported(_) => {
            CliError::Unsupported(message)
        }
        ReadError::LimitExceeded(_) => CliError::SafetyLimit(message),
        ReadError::BadMagic | ReadError::Invalid(..) | ReadError::TooLarge(_) => {
            CliError::General(message)
        }
        _ => CliError::General(message),
    }
}
