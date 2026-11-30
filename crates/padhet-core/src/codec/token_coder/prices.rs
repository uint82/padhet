//! Prices read from a token model for the optimal parser.
//!
//! The parser asks what a literal or a match costs given the coder state of
//! the path that reached it. Probabilities come from the model at the start of
//! the batch, which is what the range coder will use until the batch ends.

use crate::codec::match_finder::MIN_MATCH_LEN;
use crate::codec::optimal_parser::PriceModel;
use crate::codec::state::CoderState;

use super::length::LengthPrices;
use super::{POS_STATES, TokenModel};

pub(crate) struct TokenPrices<'a> {
    model: &'a TokenModel,
    data: &'a [u8],
    len: LengthPrices,
    rep_len: LengthPrices,
}

impl<'a> TokenPrices<'a> {
    pub(crate) fn new(model: &'a TokenModel, data: &'a [u8]) -> Self {
        Self {
            model,
            data,
            len: model.len.price_table(),
            rep_len: model.rep_len.price_table(),
        }
    }

    fn rep_price(&self, state: CoderState, pos_state: usize, rep: usize, length: u32) -> u32 {
        let index = state.state;
        let mut price = match rep {
            0 => {
                self.model.is_rep_g0[index].price(false)
                    + self.model.is_rep0_long[index][pos_state].price(true)
            }
            1 => self.model.is_rep_g0[index].price(true) + self.model.is_rep_g1[index].price(false),
            2 => {
                self.model.is_rep_g0[index].price(true)
                    + self.model.is_rep_g1[index].price(true)
                    + self.model.is_rep_g2[index].price(false)
            }
            _ => {
                self.model.is_rep_g0[index].price(true)
                    + self.model.is_rep_g1[index].price(true)
                    + self.model.is_rep_g2[index].price(true)
            }
        };
        price += self.rep_len[pos_state][(length - MIN_MATCH_LEN) as usize];
        price
    }
}

impl PriceModel for TokenPrices<'_> {
    fn price_literal(&self, position: usize, byte: u8, state: CoderState) -> u32 {
        let pos_state = position & (POS_STATES - 1);
        self.model.is_match[state.state][pos_state].price(false)
            + self
                .model
                .literal
                .price(position, self.data, byte, state.state, state.reps[0])
    }

    fn price_match(&self, position: usize, length: u32, distance: u32, state: CoderState) -> u32 {
        let pos_state = position & (POS_STATES - 1);
        let index = state.state;
        let mut price = self.model.is_match[index][pos_state].price(true);
        if let Some(rep) = state.find_rep(distance) {
            price += self.model.is_rep[index].price(true);
            price += self.rep_price(state, pos_state, rep, length);
        } else {
            price += self.model.is_rep[index].price(false);
            price += self.len[pos_state][(length - MIN_MATCH_LEN) as usize];
            price += self.model.distance.price(length, distance);
        }
        price
    }
}
