const POLYNOMIAL: u32 = 0x82f6_3b78;
const TABLE: [u32; 256] = build_table();

const fn build_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut index = 0;
    while index < 256 {
        let mut crc = index as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ POLYNOMIAL
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[index] = crc;
        index += 1;
    }
    table
}

pub(crate) fn crc32c(bytes: &[u8]) -> u32 {
    crc32c_parts(&[bytes])
}

pub(crate) fn crc32c_parts(parts: &[&[u8]]) -> u32 {
    let mut crc = !0;
    for part in parts {
        for &byte in *part {
            crc = TABLE[((crc ^ u32::from(byte)) & 0xff) as usize] ^ (crc >> 8);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32c_matches_the_known_vector() {
        assert_eq!(crc32c(b"123456789"), 0xe306_9283);
    }

    #[test]
    fn empty_input_has_a_zero_crc() {
        assert_eq!(crc32c(b""), 0);
    }

    #[test]
    fn split_parts_match_a_single_pass() {
        assert_eq!(crc32c_parts(&[b"1234", b"56789"]), crc32c(b"123456789"));
    }
}
