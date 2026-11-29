//! Shared input parsing for the block codec fuzz targets.

use padhet_core::codec::Codec;

/// Upper bound on a decoded block, in bytes.
///
/// The format allows 64 MiB blocks, but fuzzing every input at that size
/// would spend all its time in the decoder. 1 MiB matches the property tests.
pub const MAX_RAW_LEN: usize = 1 << 20;

pub struct Block<'a> {
    pub codec: Codec,
    pub raw_len: usize,
    pub encoded: &'a [u8],
}

pub fn codec_from_selector(selector: u8) -> Codec {
    match selector % 3 {
        0 => Codec::Store,
        1 => Codec::Fast,
        _ => Codec::Balanced,
    }
}

pub fn split_payload(data: &[u8]) -> Option<(Codec, &[u8])> {
    let (&selector, payload) = data.split_first()?;
    Some((codec_from_selector(selector), payload))
}

pub fn split_block(data: &[u8]) -> Option<Block<'_>> {
    let (codec, payload) = split_payload(data)?;
    let (len_bytes, encoded) = payload.split_first_chunk::<4>()?;
    let raw_len = u32::from_le_bytes(*len_bytes) as usize % (MAX_RAW_LEN + 1);
    Some(Block {
        codec,
        raw_len,
        encoded,
    })
}
