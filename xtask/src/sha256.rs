use std::fmt;
use std::io::{self, Write};

use serde::Deserialize;
use serde::de::Deserializer;
use sha2::{Digest, Sha256 as Hasher};

const SHA256_HEX_LEN: usize = 64;
const SHA256_BYTES: usize = 32;
const HEX: &[u8; 16] = b"0123456789abcdef";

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

    pub fn to_hex(self) -> String {
        let mut hex = String::with_capacity(SHA256_HEX_LEN);
        for byte in self.0 {
            hex.push(HEX[(byte >> 4) as usize] as char);
            hex.push(HEX[(byte & 0x0f) as usize] as char);
        }
        hex
    }

    pub(crate) fn from_bytes(bytes: [u8; SHA256_BYTES]) -> Self {
        Self(bytes)
    }
}

impl fmt::Display for Sha256 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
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

pub struct Sha256Writer<W> {
    inner: W,
    hasher: Hasher,
    written: u64,
}

impl<W: Write> Sha256Writer<W> {
    pub fn new(inner: W) -> Self {
        Self {
            inner,
            hasher: Hasher::new(),
            written: 0,
        }
    }

    pub fn written(&self) -> u64 {
        self.written
    }

    pub fn finish(self) -> Sha256 {
        let digest = self.hasher.finalize();
        let mut bytes = [0u8; SHA256_BYTES];
        bytes.copy_from_slice(&digest);
        Sha256::from_bytes(bytes)
    }
}

impl<W: Write> Write for Sha256Writer<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buffer)?;
        self.hasher.update(&buffer[..written]);
        self.written = self.written.saturating_add(written as u64);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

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

    #[test]
    fn sha256_round_trips_through_hex() {
        assert_eq!(
            Sha256::parse(ABC_SHA256).expect("valid hash").to_hex(),
            ABC_SHA256
        );
    }

    #[test]
    fn sha256_writer_hashes_streamed_bytes() {
        let mut writer = Sha256Writer::new(Vec::new());
        writer.write_all(b"abc").expect("write to memory");
        assert_eq!(writer.finish().to_hex(), ABC_SHA256);
    }

    #[test]
    fn sha256_writer_counts_bytes() {
        let mut writer = Sha256Writer::new(Vec::new());
        writer.write_all(b"abcd").expect("write to memory");
        assert_eq!(writer.written(), 4);
    }
}
