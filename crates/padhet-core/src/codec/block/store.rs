//! Store mode. The payload is the block verbatim.

use crate::codec::CodecError;

pub(super) fn encode(data: &[u8]) -> Vec<u8> {
    data.to_vec()
}

pub(super) fn decode(encoded: &[u8], raw_len: usize) -> Result<Vec<u8>, CodecError> {
    if encoded.len() != raw_len {
        return Err(CodecError::InvalidStoredLength);
    }
    Ok(encoded.to_vec())
}

#[cfg(test)]
mod tests;
