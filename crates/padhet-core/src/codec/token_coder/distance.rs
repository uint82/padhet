//! Distance coder.
//!
//! The distance is split into a position slot and a footer. Short distances
//! use a reverse bit tree for the footer; long distances send the high footer
//! bits raw and code the low four bits with an align tree.

use crate::codec::CodecError;
use crate::codec::entropy::{
    BitModel, BitTree, DIRECT_BIT_PRICE, reverse_decode, reverse_encode, reverse_price,
};
use crate::codec::match_finder::MIN_MATCH_LEN;
use crate::codec::range::{Decoder, Encoder};

const START_POS_MODEL_INDEX: u32 = 4;
const END_POS_MODEL_INDEX: u32 = 14;
const POS_SLOT_BITS: u32 = 6;
const POS_SLOT_MODELS: usize = 1 << POS_SLOT_BITS;
const LEN_TO_POS_STATES: usize = 4;
const FULL_DISTANCES: usize = 1 << (END_POS_MODEL_INDEX >> 1);
const ALIGN_BITS: u32 = 4;
const ALIGN_MODELS: usize = 1 << ALIGN_BITS;

pub(super) struct DistanceModel {
    pos_slot: [BitTree<POS_SLOT_MODELS>; LEN_TO_POS_STATES],
    pos_special: [BitModel; FULL_DISTANCES],
    align: BitTree<ALIGN_MODELS>,
}

impl DistanceModel {
    pub(super) fn new() -> Self {
        Self {
            pos_slot: std::array::from_fn(|_| BitTree::new(POS_SLOT_BITS)),
            pos_special: [BitModel::new(); FULL_DISTANCES],
            align: BitTree::new(ALIGN_BITS),
        }
    }

    pub(super) fn encode(&mut self, encoder: &mut Encoder, length: u32, distance: u32) {
        debug_assert!(distance > 0);
        let dist0 = distance - 1;
        let slot = pos_slot(dist0);
        self.pos_slot[len_to_pos_state(length)].encode(encoder, slot);
        if slot < START_POS_MODEL_INDEX {
            return;
        }
        let footer_bits = (slot >> 1) - 1;
        let base = (2 | (slot & 1)) << footer_bits;
        if slot < END_POS_MODEL_INDEX {
            let models = &mut self.pos_special[base as usize..];
            reverse_encode(models, footer_bits, dist0 - base, encoder);
        } else {
            let high = (dist0 - base) >> ALIGN_BITS;
            encoder.encode_direct_bits(high, footer_bits - ALIGN_BITS);
            let low = (dist0 - base) & (ALIGN_MODELS as u32 - 1);
            self.align.reverse_encode(encoder, low);
        }
    }

    pub(super) fn decode(
        &mut self,
        decoder: &mut Decoder<'_>,
        length: u32,
    ) -> Result<u32, CodecError> {
        let slot = self.pos_slot[len_to_pos_state(length)].decode(decoder)?;
        if slot < START_POS_MODEL_INDEX {
            return Ok(slot + 1);
        }
        let footer_bits = (slot >> 1) - 1;
        let base = (2 | (slot & 1)) << footer_bits;
        let dist0 = if slot < END_POS_MODEL_INDEX {
            let models = &mut self.pos_special[base as usize..];
            base + reverse_decode(models, footer_bits, decoder)?
        } else {
            let high = decoder.decode_direct_bits(footer_bits - ALIGN_BITS)?;
            let low = self.align.reverse_decode(decoder)?;
            base + (high << ALIGN_BITS) + low
        };
        dist0.checked_add(1).ok_or(CodecError::InvalidDistance)
    }

    pub(super) fn price(&self, length: u32, distance: u32) -> u32 {
        debug_assert!(distance > 0);
        let dist0 = distance - 1;
        let slot = pos_slot(dist0);
        let mut price = self.pos_slot[len_to_pos_state(length)].price(slot);
        if slot < START_POS_MODEL_INDEX {
            return price;
        }
        let footer_bits = (slot >> 1) - 1;
        let base = (2 | (slot & 1)) << footer_bits;
        if slot < END_POS_MODEL_INDEX {
            price += reverse_price(
                &self.pos_special[base as usize..],
                footer_bits,
                dist0 - base,
            );
        } else {
            price += (footer_bits - ALIGN_BITS) * DIRECT_BIT_PRICE;
            price += self
                .align
                .reverse_price((dist0 - base) & (ALIGN_MODELS as u32 - 1));
        }
        price
    }
}

fn pos_slot(dist0: u32) -> u32 {
    if dist0 < START_POS_MODEL_INDEX {
        dist0
    } else {
        let log = 31 - dist0.leading_zeros();
        let shift = log - 1;
        (shift << 1) + (dist0 >> shift)
    }
}

fn len_to_pos_state(length: u32) -> usize {
    length
        .saturating_sub(MIN_MATCH_LEN)
        .min(LEN_TO_POS_STATES as u32 - 1) as usize
}
