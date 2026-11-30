//! Token coder for the balanced block codec.
//!
//! The parser produces literals and plain matches. This module codes them
//! with LZMA style adaptive models and turns a match at a recent distance
//! into a rep, which is cheaper than repeating the distance.

mod distance;
mod length;
mod literal;
mod prices;

pub(crate) use prices::TokenPrices;

use crate::codec::CodecError;
use crate::codec::entropy::BitModel;
use crate::codec::match_finder::{MAX_MATCH_LEN, MIN_MATCH_LEN};
use crate::codec::optimal_parser::Token;
use crate::codec::range::{Decoder, Encoder};
use crate::codec::state::{CoderState, STATES};

use self::distance::DistanceModel;
use self::length::LengthModel;
use self::literal::LiteralModel;

const POS_STATES: usize = 4;

pub(crate) struct TokenModel {
    is_match: [[BitModel; POS_STATES]; STATES],
    is_rep: [BitModel; STATES],
    is_rep_g0: [BitModel; STATES],
    is_rep_g1: [BitModel; STATES],
    is_rep_g2: [BitModel; STATES],
    is_rep0_long: [[BitModel; POS_STATES]; STATES],
    literal: LiteralModel,
    len: LengthModel,
    rep_len: LengthModel,
    distance: DistanceModel,
    state: CoderState,
}

impl TokenModel {
    pub(crate) fn new() -> Self {
        Self {
            is_match: [[BitModel::new(); POS_STATES]; STATES],
            is_rep: [BitModel::new(); STATES],
            is_rep_g0: [BitModel::new(); STATES],
            is_rep_g1: [BitModel::new(); STATES],
            is_rep_g2: [BitModel::new(); STATES],
            is_rep0_long: [[BitModel::new(); POS_STATES]; STATES],
            literal: LiteralModel::new(),
            len: LengthModel::new(),
            rep_len: LengthModel::new(),
            distance: DistanceModel::new(),
            state: CoderState::new(),
        }
    }

    pub(crate) fn encode(
        &mut self,
        encoder: &mut Encoder,
        token: Token,
        position: usize,
        data: &[u8],
    ) {
        let pos_state = position & (POS_STATES - 1);
        let state = self.state.state;
        match token {
            Token::Literal(byte) => {
                self.is_match[state][pos_state].encode(encoder, false);
                self.literal
                    .encode(encoder, position, data, byte, state, self.state.reps[0]);
                self.state = self.state.after_literal();
            }
            Token::Match { length, distance } => {
                debug_assert!((MIN_MATCH_LEN..=MAX_MATCH_LEN).contains(&length));
                debug_assert!(distance > 0 && distance as usize <= position);
                self.is_match[state][pos_state].encode(encoder, true);
                if let Some(rep) = self.state.find_rep(distance) {
                    self.is_rep[state].encode(encoder, true);
                    self.encode_rep(encoder, pos_state, rep, length);
                    self.state = self.state.after_rep(rep);
                } else {
                    self.is_rep[state].encode(encoder, false);
                    self.len.encode(encoder, pos_state, length - MIN_MATCH_LEN);
                    self.distance.encode(encoder, length, distance);
                    self.state = self.state.after_match(distance);
                }
            }
        }
    }

    pub(crate) fn decode(
        &mut self,
        decoder: &mut Decoder<'_>,
        output: &[u8],
    ) -> Result<Token, CodecError> {
        let position = output.len();
        let pos_state = position & (POS_STATES - 1);
        let state = self.state.state;
        if !self.is_match[state][pos_state].decode(decoder)? {
            let byte = self
                .literal
                .decode(decoder, output, state, self.state.reps[0])?;
            self.state = self.state.after_literal();
            return Ok(Token::Literal(byte));
        }
        if self.is_rep[state].decode(decoder)? {
            let (rep, length) = self.decode_rep(decoder, pos_state)?;
            self.state = self.state.after_rep(rep);
            let distance = self.state.reps[0];
            if distance as usize > position {
                return Err(CodecError::InvalidDistance);
            }
            return Ok(Token::Match { length, distance });
        }
        let length = self.len.decode(decoder, pos_state)? + MIN_MATCH_LEN;
        if length > MAX_MATCH_LEN {
            return Err(CodecError::InvalidLength);
        }
        let distance = self.distance.decode(decoder, length)?;
        if distance as usize > position {
            return Err(CodecError::InvalidDistance);
        }
        self.state = self.state.after_match(distance);
        Ok(Token::Match { length, distance })
    }

    fn encode_rep(&mut self, encoder: &mut Encoder, pos_state: usize, rep: usize, length: u32) {
        let state = self.state.state;
        if rep == 0 {
            self.is_rep_g0[state].encode(encoder, false);
            self.is_rep0_long[state][pos_state].encode(encoder, true);
        } else {
            self.is_rep_g0[state].encode(encoder, true);
            if rep == 1 {
                self.is_rep_g1[state].encode(encoder, false);
            } else {
                self.is_rep_g1[state].encode(encoder, true);
                self.is_rep_g2[state].encode(encoder, rep == 3);
            }
        }
        self.rep_len
            .encode(encoder, pos_state, length - MIN_MATCH_LEN);
    }

    fn decode_rep(
        &mut self,
        decoder: &mut Decoder<'_>,
        pos_state: usize,
    ) -> Result<(usize, u32), CodecError> {
        let state = self.state.state;
        let rep = if !self.is_rep_g0[state].decode(decoder)? {
            if !self.is_rep0_long[state][pos_state].decode(decoder)? {
                return Err(CodecError::InvalidToken);
            }
            0
        } else if !self.is_rep_g1[state].decode(decoder)? {
            1
        } else if !self.is_rep_g2[state].decode(decoder)? {
            2
        } else {
            3
        };
        let length = self.rep_len.decode(decoder, pos_state)? + MIN_MATCH_LEN;
        if length > MAX_MATCH_LEN {
            return Err(CodecError::InvalidLength);
        }
        Ok((rep, length))
    }

    pub(crate) fn state(&self) -> CoderState {
        self.state
    }
}

#[cfg(test)]
mod tests;
