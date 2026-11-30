//! Literal coder.
//!
//! A literal is eight binary decisions down a tree selected by the previous
//! byte. After a match the tree is biased by the byte at the most recent
//! distance, which is the matched literal mode from LZMA.

use crate::codec::CodecError;
use crate::codec::entropy::BitModel;
use crate::codec::range::{Decoder, Encoder};

const CONTEXT_BITS: u32 = 3;
const CONTEXTS: usize = 1 << CONTEXT_BITS;
const MODELS: usize = 0x300;
const MATCHED_STATE: usize = 7;

pub(super) struct LiteralModel {
    contexts: Vec<[BitModel; MODELS]>,
}

impl LiteralModel {
    pub(super) fn new() -> Self {
        Self {
            contexts: vec![[BitModel::new(); MODELS]; CONTEXTS],
        }
    }

    pub(super) fn encode(
        &mut self,
        encoder: &mut Encoder,
        position: usize,
        data: &[u8],
        byte: u8,
        state: usize,
        rep0: u32,
    ) {
        let models = &mut self.contexts[context(data, position)];
        if state >= MATCHED_STATE && rep0 as usize <= position {
            let match_byte = data[position - rep0 as usize];
            encode_matched(models, encoder, byte, match_byte);
        } else {
            encode_normal(models, encoder, byte);
        }
    }

    pub(super) fn decode(
        &mut self,
        decoder: &mut Decoder<'_>,
        output: &[u8],
        state: usize,
        rep0: u32,
    ) -> Result<u8, CodecError> {
        let models = &mut self.contexts[context(output, output.len())];
        if state >= MATCHED_STATE && rep0 as usize <= output.len() {
            let match_byte = output[output.len() - rep0 as usize];
            decode_matched(models, decoder, match_byte)
        } else {
            decode_normal(models, decoder)
        }
    }

    pub(super) fn price(
        &self,
        position: usize,
        data: &[u8],
        byte: u8,
        state: usize,
        rep0: u32,
    ) -> u32 {
        let models = &self.contexts[context(data, position)];
        if state >= MATCHED_STATE && rep0 as usize <= position {
            matched_price(models, byte, data[position - rep0 as usize])
        } else {
            price(models, byte)
        }
    }
}

fn context(data: &[u8], position: usize) -> usize {
    let previous = position.checked_sub(1).map_or(0, |index| data[index]);
    (previous >> (8 - CONTEXT_BITS)) as usize
}

fn encode_normal(models: &mut [BitModel; MODELS], encoder: &mut Encoder, byte: u8) {
    let mut symbol = 0x100 | u32::from(byte);
    while symbol < 0x10000 {
        let bit = (symbol >> 7) & 1 != 0;
        models[(symbol >> 8) as usize].encode(encoder, bit);
        symbol <<= 1;
    }
}

fn decode_normal(
    models: &mut [BitModel; MODELS],
    decoder: &mut Decoder<'_>,
) -> Result<u8, CodecError> {
    let mut symbol = 1u32;
    while symbol < 0x100 {
        let bit = models[symbol as usize].decode(decoder)?;
        symbol = (symbol << 1) | u32::from(bit);
    }
    Ok((symbol - 0x100) as u8)
}

fn encode_matched(
    models: &mut [BitModel; MODELS],
    encoder: &mut Encoder,
    byte: u8,
    match_byte: u8,
) {
    let mut symbol = 0x100 | u32::from(byte);
    let mut offset = 0x100;
    let mut match_byte = u32::from(match_byte);
    while symbol < 0x10000 {
        match_byte <<= 1;
        let index = offset + (match_byte & offset) + (symbol >> 8);
        let bit = (symbol >> 7) & 1 != 0;
        symbol <<= 1;
        offset &= !(match_byte ^ symbol);
        models[index as usize].encode(encoder, bit);
    }
}

fn decode_matched(
    models: &mut [BitModel; MODELS],
    decoder: &mut Decoder<'_>,
    match_byte: u8,
) -> Result<u8, CodecError> {
    let mut symbol = 1u32;
    let mut offset = 0x100;
    let mut match_byte = u32::from(match_byte);
    while symbol < 0x100 {
        match_byte <<= 1;
        let bit = offset;
        offset &= match_byte;
        let index = offset + bit + symbol;
        let decoded = models[index as usize].decode(decoder)?;
        symbol = (symbol << 1) | u32::from(decoded);
        if !decoded {
            offset ^= bit;
        }
    }
    Ok((symbol - 0x100) as u8)
}

fn price(models: &[BitModel; MODELS], byte: u8) -> u32 {
    let mut symbol = 0x100 | u32::from(byte);
    let mut price = 0;
    while symbol < 0x10000 {
        let bit = (symbol >> 7) & 1 != 0;
        price += models[(symbol >> 8) as usize].price(bit);
        symbol <<= 1;
    }
    price
}

fn matched_price(models: &[BitModel; MODELS], byte: u8, match_byte: u8) -> u32 {
    let mut symbol = 0x100 | u32::from(byte);
    let mut offset = 0x100;
    let mut match_byte = u32::from(match_byte);
    let mut price = 0;
    while symbol < 0x10000 {
        match_byte <<= 1;
        let index = offset + (match_byte & offset) + (symbol >> 8);
        let bit = (symbol >> 7) & 1 != 0;
        symbol <<= 1;
        offset &= !(match_byte ^ symbol);
        price += models[index as usize].price(bit);
    }
    price
}
