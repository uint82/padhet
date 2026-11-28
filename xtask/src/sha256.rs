use serde::Deserialize;
use serde::de::Deserializer;

const SHA256_HEX_LEN: usize = 64;
const SHA256_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Sha256([u8; SHA256_BYTES]);

impl Sha256 {
    pub fn parse(hex: &str) -> Result<Self, &'static str> {
        if hex.len() != SHA256_HEX_LEN {
            return Err("sha256 must be 64 lowercase hex characters");
        }

        let mut bytes = [0u8; SHA256_BYTES];
        for (index, pair) in hex.as_bytes().chunks_exact(2).enumerate() {
            bytes[index] = (hex_value(pair[0])? << 4) | hex_value(pair[1])?;
        }
        Ok(Self(bytes))
    }
}

impl<'de> Deserialize<'de> for Sha256 {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let hex = String::deserialize(deserializer)?;
        Self::parse(&hex).map_err(serde::de::Error::custom)
    }
}

fn hex_value(byte: u8) -> Result<u8, &'static str> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err("sha256 must be 64 lowercase hex characters"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_rejects_short_values() {
        assert!(Sha256::parse("00").is_err());
    }

    #[test]
    fn sha256_rejects_uppercase_values() {
        assert!(Sha256::parse(&"A".repeat(64)).is_err());
    }

    #[test]
    fn sha256_accepts_lowercase_hex() {
        assert!(Sha256::parse(&"0".repeat(64)).is_ok());
    }
}
