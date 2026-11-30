use padhet_core::format::EntryType;

use super::*;

#[test]
fn mode_string_describes_a_regular_file() {
    assert_eq!(mode_string(EntryType::File, 0o644), "-rw-r--r--");
}

#[test]
fn mode_string_keeps_special_bits() {
    assert_eq!(mode_string(EntryType::File, 0o4755), "-rwsr-xr-x");
    assert_eq!(mode_string(EntryType::File, 0o4644), "-rwSr--r--");
    assert_eq!(mode_string(EntryType::File, 0o2755), "-rwxr-sr-x");
    assert_eq!(mode_string(EntryType::Directory, 0o1777), "drwxrwxrwt");
    assert_eq!(mode_string(EntryType::Directory, 0o1666), "drw-rw-rwT");
}

#[test]
fn mode_string_uses_the_entry_type() {
    let cases = [
        (EntryType::File, '-'),
        (EntryType::Directory, 'd'),
        (EntryType::Symlink, 'l'),
        (EntryType::Hardlink, '-'),
        (EntryType::Fifo, 'p'),
        (EntryType::Socket, 's'),
        (EntryType::BlockDevice, 'b'),
        (EntryType::CharDevice, 'c'),
    ];

    for (entry_type, expected) in cases {
        assert_eq!(mode_string(entry_type, 0).chars().next(), Some(expected));
    }
}

#[test]
fn format_mtime_formats_the_epoch() {
    assert_eq!(format_mtime(0), "1970-01-01T00:00:00.000Z");
}

#[test]
fn format_mtime_handles_times_before_the_epoch() {
    assert_eq!(format_mtime(-1), "1969-12-31T23:59:59.999Z");
}

#[test]
fn format_mtime_handles_a_leap_day() {
    assert_eq!(format_mtime(1_709_164_800_000), "2024-02-29T00:00:00.000Z");
}

#[test]
fn human_text_escapes_control_characters() {
    assert_eq!(human_text("a\nb\tc\\d"), r"a\nb\tc\\d");
}

#[test]
fn json_string_escapes_quotes_and_backslashes() {
    assert_eq!(json_string(r#"a"b\c"#), r#""a\"b\\c""#);
}

#[test]
fn json_string_escapes_control_characters() {
    assert_eq!(json_string("a\nb\tc"), r#""a\nb\tc""#);
}

#[test]
fn json_string_keeps_unicode() {
    assert_eq!(json_string("café"), "\"café\"");
}
