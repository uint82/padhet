//! Block codec dispatch.
//!
//! Store mode copies the block. Fast and balanced modes parse it into
//! literals and matches, then code the tokens with the same adaptive model;
//! only the parser differs. The decoder needs the raw length from the block
//! header; the payload has no length prefix.

mod fast;
mod store;

use crate::codec::Codec;
use crate::codec::CodecError;
use crate::codec::match_finder::BinaryTreeFinder;
use crate::codec::optimal_parser::{OptimalParser, Token};
use crate::codec::range::{Decoder, Encoder};
use crate::codec::token_coder::{TokenModel, TokenPrices};

const WINDOW_SIZE: usize = 64 * 1024 * 1024;
const MATCH_FINDER_DEPTH: usize = 128;
const LOOKAHEAD: usize = 8192;
const INITIAL_CAPACITY_LIMIT: usize = 1 << 20;

pub fn encode(data: &[u8], codec: Codec) -> Vec<u8> {
    match codec {
        Codec::Store => store::encode(data),
        Codec::Fast => fast::encode(data),
        Codec::Balanced => encode_balanced(data),
    }
}

pub fn decode(encoded: &[u8], raw_len: usize, codec: Codec) -> Result<Vec<u8>, CodecError> {
    match codec {
        Codec::Store => store::decode(encoded, raw_len),
        Codec::Fast | Codec::Balanced => decode_tokens(encoded, raw_len),
    }
}

fn encode_balanced(data: &[u8]) -> Vec<u8> {
    let mut finder =
        BinaryTreeFinder::new(data, WINDOW_SIZE.min(data.len().max(1)), MATCH_FINDER_DEPTH);
    let mut parser = OptimalParser::new(
        data,
        |position, matches| finder.find(position, matches),
        LOOKAHEAD,
    );
    let mut encoder = TokenEncoder::new();
    let mut tokens = Vec::new();
    while !parser.is_done() {
        {
            let prices = TokenPrices::new(&encoder.model, data);
            parser.parse_batch(&prices, encoder.model.state(), &mut tokens);
        }
        encoder.write(&tokens, data);
    }
    encoder.finish()
}

fn encode_tokens(data: &[u8], tokens: &[Token]) -> Vec<u8> {
    let mut encoder = TokenEncoder::new();
    encoder.write(tokens, data);
    encoder.finish()
}

struct TokenEncoder {
    model: TokenModel,
    range: Encoder,
    position: usize,
}

impl TokenEncoder {
    fn new() -> Self {
        Self {
            model: TokenModel::new(),
            range: Encoder::new(),
            position: 0,
        }
    }

    fn write(&mut self, tokens: &[Token], data: &[u8]) {
        for &token in tokens {
            self.model
                .encode(&mut self.range, token, self.position, data);
            self.position += token.len();
        }
    }

    fn finish(self) -> Vec<u8> {
        self.range.finish()
    }
}

fn decode_tokens(encoded: &[u8], raw_len: usize) -> Result<Vec<u8>, CodecError> {
    let mut decoder = Decoder::new(encoded)?;
    let mut model = TokenModel::new();
    let mut output = Vec::with_capacity(raw_len.min(INITIAL_CAPACITY_LIMIT));
    while output.len() < raw_len {
        let token = model.decode(&mut decoder, &output)?;
        if token.len() > raw_len - output.len() {
            return Err(CodecError::InvalidLength);
        }
        match token {
            Token::Literal(byte) => output.push(byte),
            Token::Match { length, distance } => copy_match(&mut output, length, distance)?,
        }
    }
    Ok(output)
}

fn copy_match(output: &mut Vec<u8>, length: u32, distance: u32) -> Result<(), CodecError> {
    let distance = distance as usize;
    if distance == 0 || distance > output.len() {
        return Err(CodecError::InvalidDistance);
    }
    let start = output.len() - distance;
    let length = length as usize;
    output.reserve(length);
    if distance >= length {
        output.extend_from_within(start..start + length);
    } else {
        for _ in 0..length {
            let byte = output[output.len() - distance];
            output.push(byte);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
