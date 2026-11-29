//! Adaptive binary models and price estimates.
//!
//! A model stores the probability that its next bit is zero as an 11-bit
//! integer. Prices are in sixteenths of a bit and use the same table as the
//! LZMA reference encoder, so the parser and the encoder agree on what a
//! symbol costs.

use super::range::{Decoder, Encoder, PROB_TOTAL, RangeError};

const PROB_BITS: u32 = 11;
const PRICE_MOVE_BITS: u32 = 4;
const PRICE_SHIFT_BITS: u32 = 4;
const PRICE_TABLE_LEN: usize = (PROB_TOTAL as usize) >> PRICE_MOVE_BITS;

/// Price of one direct bit, which no model can compress.
pub(crate) const DIRECT_BIT_PRICE: u32 = 1 << PRICE_SHIFT_BITS;

#[derive(Debug, Clone, Copy)]
pub(crate) struct BitModel {
    prob_zero: u16,
}

impl BitModel {
    pub(crate) const fn new() -> Self {
        Self {
            prob_zero: PROB_TOTAL / 2,
        }
    }

    pub(crate) fn encode(&mut self, encoder: &mut Encoder, bit: bool) {
        encoder.encode_bit(&mut self.prob_zero, bit);
    }

    pub(crate) fn decode(&mut self, decoder: &mut Decoder<'_>) -> Result<bool, RangeError> {
        decoder.decode_bit(&mut self.prob_zero)
    }

    pub(crate) fn price(&self, bit: bool) -> u32 {
        let mask = if bit { PROB_TOTAL - 1 } else { 0 };
        let index = (self.prob_zero ^ mask) >> PRICE_MOVE_BITS;
        PRICE_TABLE[index as usize]
    }
}

/// A binary tree whose leaves are symbols of `bits` bits.
///
/// `N` must equal `1 << bits`. Symbols are written most significant bit
/// first, except in the reverse variants used by the distance coder.
#[derive(Debug, Clone)]
pub(crate) struct BitTree<const N: usize> {
    models: [BitModel; N],
    bits: u32,
}

impl<const N: usize> BitTree<N> {
    pub(crate) fn new(bits: u32) -> Self {
        assert_eq!(1usize << bits, N, "bit tree size must match its depth");
        Self {
            models: std::array::from_fn(|_| BitModel::new()),
            bits,
        }
    }

    pub(crate) fn encode(&mut self, encoder: &mut Encoder, symbol: u32) {
        debug_assert!(symbol < 1 << self.bits);
        let mut index = 1;
        for shift in (0..self.bits).rev() {
            let bit = (symbol >> shift) & 1 != 0;
            self.models[index].encode(encoder, bit);
            index = (index << 1) | usize::from(bit);
        }
    }

    pub(crate) fn decode(&mut self, decoder: &mut Decoder<'_>) -> Result<u32, RangeError> {
        let mut index = 1;
        for _ in 0..self.bits {
            let bit = self.models[index].decode(decoder)?;
            index = (index << 1) | usize::from(bit);
        }
        Ok((index - (1 << self.bits)) as u32)
    }

    pub(crate) fn reverse_encode(&mut self, encoder: &mut Encoder, symbol: u32) {
        debug_assert!(symbol < 1 << self.bits);
        let mut index = 1;
        for shift in 0..self.bits {
            let bit = (symbol >> shift) & 1 != 0;
            self.models[index].encode(encoder, bit);
            index = (index << 1) | usize::from(bit);
        }
    }

    pub(crate) fn reverse_decode(&mut self, decoder: &mut Decoder<'_>) -> Result<u32, RangeError> {
        let mut index = 1;
        let mut symbol = 0;
        for shift in 0..self.bits {
            let bit = self.models[index].decode(decoder)?;
            symbol |= u32::from(bit) << shift;
            index = (index << 1) | usize::from(bit);
        }
        Ok(symbol)
    }

    pub(crate) fn price(&self, symbol: u32) -> u32 {
        debug_assert!(symbol < 1 << self.bits);
        let mut index = 1;
        let mut price = 0;
        for shift in (0..self.bits).rev() {
            let bit = (symbol >> shift) & 1 != 0;
            price += self.models[index].price(bit);
            index = (index << 1) | usize::from(bit);
        }
        price
    }

    pub(crate) fn reverse_price(&self, symbol: u32) -> u32 {
        debug_assert!(symbol < 1 << self.bits);
        let mut index = 1;
        let mut price = 0;
        for shift in 0..self.bits {
            let bit = (symbol >> shift) & 1 != 0;
            price += self.models[index].price(bit);
            index = (index << 1) | usize::from(bit);
        }
        price
    }
}

/// Reverse bit tree over a slice of models.
///
/// The distance coder keeps one flat table and gives each slot a window into
/// it, so it cannot use [`BitTree`] directly. Index 0 of the slice is unused,
/// matching the tree index that starts at one.
pub(crate) fn reverse_encode(
    models: &mut [BitModel],
    bits: u32,
    symbol: u32,
    encoder: &mut Encoder,
) {
    debug_assert!(symbol < 1 << bits);
    let mut index = 1;
    for shift in 0..bits {
        let bit = (symbol >> shift) & 1 != 0;
        models[index].encode(encoder, bit);
        index = (index << 1) | usize::from(bit);
    }
}

pub(crate) fn reverse_decode(
    models: &mut [BitModel],
    bits: u32,
    decoder: &mut Decoder<'_>,
) -> Result<u32, RangeError> {
    let mut index = 1;
    let mut symbol = 0;
    for shift in 0..bits {
        let bit = models[index].decode(decoder)?;
        symbol |= u32::from(bit) << shift;
        index = (index << 1) | usize::from(bit);
    }
    Ok(symbol)
}

pub(crate) fn reverse_price(models: &[BitModel], bits: u32, symbol: u32) -> u32 {
    debug_assert!(symbol < 1 << bits);
    let mut index = 1;
    let mut price = 0;
    for shift in 0..bits {
        let bit = (symbol >> shift) & 1 != 0;
        price += models[index].price(bit);
        index = (index << 1) | usize::from(bit);
    }
    price
}

const PRICE_TABLE: [u32; PRICE_TABLE_LEN] = build_price_table();

const fn build_price_table() -> [u32; PRICE_TABLE_LEN] {
    let mut table = [0; PRICE_TABLE_LEN];
    let mut index = 0;
    while index < PRICE_TABLE_LEN {
        let mut weight = ((index as u32) << PRICE_MOVE_BITS) + (1 << (PRICE_MOVE_BITS - 1));
        let mut bit_count = 0;
        let mut cycle = 0;
        while cycle < PRICE_SHIFT_BITS {
            weight *= weight;
            bit_count <<= 1;
            while weight >= 1 << 16 {
                weight >>= 1;
                bit_count += 1;
            }
            cycle += 1;
        }
        table[index] = (PROB_BITS << PRICE_SHIFT_BITS) - 15 - bit_count;
        index += 1;
    }
    table
}

#[cfg(test)]
mod tests;
