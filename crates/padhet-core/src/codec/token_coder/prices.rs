//! Prices read from a token model for the optimal parser.
//!
//! The parser runs before the encoder, so it sees the model as it starts:
//! uniform probabilities, initial state, and initial rep distances. The
//! encoder adapts as it goes; the prices are a snapshot, not a prediction of
//! the exact cost.

use crate::codec::match_finder::MIN_MATCH_LEN;
use crate::codec::optimal_parser::PriceModel;

use super::{POS_STATES, TokenModel};

pub(crate) struct TokenPrices<'a> {
    model: &'a TokenModel,
    data: &'a [u8],
}

impl<'a> TokenPrices<'a> {
    pub(crate) fn new(model: &'a TokenModel, data: &'a [u8]) -> Self {
        Self { model, data }
    }

    fn rep_price(&self, state: usize, pos_state: usize, rep: usize, length: u32) -> u32 {
        let mut price = match rep {
            0 => {
                self.model.is_rep_g0[state].price(false)
                    + self.model.is_rep0_long[state][pos_state].price(true)
            }
            1 => self.model.is_rep_g0[state].price(true) + self.model.is_rep_g1[state].price(false),
            2 => {
                self.model.is_rep_g0[state].price(true)
                    + self.model.is_rep_g1[state].price(true)
                    + self.model.is_rep_g2[state].price(false)
            }
            _ => {
                self.model.is_rep_g0[state].price(true)
                    + self.model.is_rep_g1[state].price(true)
                    + self.model.is_rep_g2[state].price(true)
            }
        };
        price += self.model.rep_len.price(pos_state, length - MIN_MATCH_LEN);
        price
    }
}

impl PriceModel for TokenPrices<'_> {
    fn price_literal(&self, position: usize, byte: u8) -> u32 {
        let pos_state = position & (POS_STATES - 1);
        self.model.is_match[self.model.state][pos_state].price(false)
            + self.model.literal.price(position, self.data, byte)
    }

    fn price_match(&self, position: usize, length: u32, distance: u32) -> u32 {
        let pos_state = position & (POS_STATES - 1);
        let state = self.model.state;
        let mut price = self.model.is_match[state][pos_state].price(true);
        if let Some(rep) = self.model.find_rep(distance) {
            price += self.model.is_rep[state].price(true);
            price += self.rep_price(state, pos_state, rep, length);
        } else {
            price += self.model.is_rep[state].price(false);
            price += self.model.len.price(pos_state, length - MIN_MATCH_LEN);
            price += self.model.distance.price(length, distance);
        }
        price
    }
}
