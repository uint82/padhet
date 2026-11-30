use super::*;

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
