//! Balanced block codec.
//!
//! The payload is a range coded token stream. The decoder needs the raw
//! length from the block header; the payload itself has no length prefix.

use crate::codec::CodecError;
use crate::codec::match_finder::MatchFinder;
use crate::codec::optimal_parser::{OptimalParser, Token};
use crate::codec::range::{Decoder, Encoder};
use crate::codec::token_coder::{TokenModel, TokenPrices};

const WINDOW_SIZE: usize = 64 * 1024 * 1024;
const MATCH_FINDER_DEPTH: usize = 32;
const LOOKAHEAD: usize = 64;
const INITIAL_CAPACITY_LIMIT: usize = 1 << 20;

pub(crate) fn encode(data: &[u8]) -> Vec<u8> {
    let mut finder = MatchFinder::new(data, WINDOW_SIZE.min(data.len().max(1)), MATCH_FINDER_DEPTH);
    let mut model = TokenModel::new();
    let mut tokens = Vec::new();
    {
        let prices = TokenPrices::new(&model, data);
        OptimalParser::new(
            data,
            &prices,
            |position, matches| finder.find(position, matches),
            LOOKAHEAD,
        )
        .parse(&mut tokens);
    }
    let mut encoder = Encoder::new();
    let mut position = 0;
    for token in tokens {
        model.encode(&mut encoder, token, position, data);
        position += token.len();
    }
    encoder.finish()
}

pub(crate) fn decode(encoded: &[u8], raw_len: usize) -> Result<Vec<u8>, CodecError> {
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
