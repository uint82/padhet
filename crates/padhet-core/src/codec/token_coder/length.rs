//! Match length coder.
//!
//! Lengths are offset by the minimum match length and split into low, mid,
//! and high ranges. The low and mid trees are conditioned on the position
//! state; the high tree is shared.

use crate::codec::entropy::{BitModel, BitTree};
use crate::codec::range::{Decoder, Encoder, RangeError};

use super::POS_STATES;

const LOW_BITS: u32 = 3;
const MID_BITS: u32 = 3;
const HIGH_BITS: u32 = 8;
const LOW_SYMBOLS: u32 = 1 << LOW_BITS;
const MID_SYMBOLS: u32 = 1 << MID_BITS;
const HIGH_SYMBOLS: u32 = 1 << HIGH_BITS;
const SYMBOL_COUNT: u32 = LOW_SYMBOLS * 2 + HIGH_SYMBOLS;

pub(super) type LengthPrices = [[u32; SYMBOL_COUNT as usize]; POS_STATES];

pub(super) struct LengthModel {
    choice: BitModel,
    choice2: BitModel,
    low: [BitTree<8>; POS_STATES],
    mid: [BitTree<8>; POS_STATES],
    high: BitTree<256>,
}

impl LengthModel {
    pub(super) fn new() -> Self {
        Self {
            choice: BitModel::new(),
            choice2: BitModel::new(),
            low: std::array::from_fn(|_| BitTree::new(LOW_BITS)),
            mid: std::array::from_fn(|_| BitTree::new(MID_BITS)),
            high: BitTree::new(HIGH_BITS),
        }
    }

    pub(super) fn encode(&mut self, encoder: &mut Encoder, pos_state: usize, symbol: u32) {
        debug_assert!(symbol < SYMBOL_COUNT);
        if symbol < LOW_SYMBOLS {
            self.choice.encode(encoder, false);
            self.low[pos_state].encode(encoder, symbol);
        } else if symbol < LOW_SYMBOLS + MID_SYMBOLS {
            self.choice.encode(encoder, true);
            self.choice2.encode(encoder, false);
            self.mid[pos_state].encode(encoder, symbol - LOW_SYMBOLS);
        } else {
            self.choice.encode(encoder, true);
            self.choice2.encode(encoder, true);
            self.high
                .encode(encoder, symbol - LOW_SYMBOLS - MID_SYMBOLS);
        }
    }

    pub(super) fn decode(
        &mut self,
        decoder: &mut Decoder<'_>,
        pos_state: usize,
    ) -> Result<u32, RangeError> {
        if !self.choice.decode(decoder)? {
            self.low[pos_state].decode(decoder)
        } else if !self.choice2.decode(decoder)? {
            Ok(self.mid[pos_state].decode(decoder)? + LOW_SYMBOLS)
        } else {
            Ok(self.high.decode(decoder)? + LOW_SYMBOLS + MID_SYMBOLS)
        }
    }

    pub(super) fn price_table(&self) -> LengthPrices {
        std::array::from_fn(|pos_state| {
            std::array::from_fn(|symbol| self.price(pos_state, symbol as u32))
        })
    }

    fn price(&self, pos_state: usize, symbol: u32) -> u32 {
        if symbol < LOW_SYMBOLS {
            self.choice.price(false) + self.low[pos_state].price(symbol)
        } else if symbol < LOW_SYMBOLS + MID_SYMBOLS {
            self.choice.price(true)
                + self.choice2.price(false)
                + self.mid[pos_state].price(symbol - LOW_SYMBOLS)
        } else {
            self.choice.price(true)
                + self.choice2.price(true)
                + self.high.price(symbol - LOW_SYMBOLS - MID_SYMBOLS)
        }
    }
}
