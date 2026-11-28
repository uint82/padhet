const KIB: u64 = 1024;
const MIB: u64 = KIB * 1024;
const GIB: u64 = MIB * 1024;

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_below_one_kib_are_plain_bytes() {
        assert_eq!(format_bytes(1023), "1023 B");
    }

    #[test]
    fn kibibytes_use_one_decimal() {
        assert_eq!(format_bytes(KIB), "1.0 KiB");
    }

    #[test]
    fn mebibytes_use_one_decimal() {
        assert_eq!(format_bytes(MIB), "1.0 MiB");
    }

    #[test]
    fn gibibytes_use_one_decimal() {
        assert_eq!(format_bytes(GIB), "1.0 GiB");
    }
}
