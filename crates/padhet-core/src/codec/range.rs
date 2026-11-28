//! Binary range coder.
//!
//! Probabilities are 11-bit integers in `1..=2047` and represent the chance
//! that the next bit is zero. Encoder and decoder must update them in
//! lockstep; one missed update corrupts everything after it.
//!
//! The stream carries no symbol count, so the caller must know how many
//! symbols to decode. That is why this module stays inside the crate.

use std::error::Error;
use std::fmt;

const PROB_BITS: u32 = 11;
pub(crate) const PROB_TOTAL: u16 = 1 << PROB_BITS;
const MOVE_BITS: u32 = 5;
const RANGE_TOP: u32 = 1 << 24;
const FLUSH_BYTES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RangeError {
    UnexpectedEnd,
}

impl fmt::Display for RangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("range coder input ended unexpectedly")
    }
}

impl Error for RangeError {}

#[derive(Debug)]
pub(crate) struct Encoder {
    low: u64,
    range: u32,
    cache: u8,
    cache_size: u64,
    output: Vec<u8>,
}

impl Encoder {
    pub(crate) fn new() -> Self {
        Self {
            low: 0,
            range: u32::MAX,
            cache: 0,
            cache_size: 1,
            output: Vec::new(),
        }
    }

    pub(crate) fn encode_bit(&mut self, prob_zero: &mut u16, bit: bool) {
        let lower = lower_bound(self.range, *prob_zero);
        if bit {
            self.low += u64::from(lower);
            self.range -= lower;
        } else {
            self.range = lower;
        }
        update_probability(prob_zero, bit);
        self.normalize();
    }

    pub(crate) fn encode_direct_bits(&mut self, value: u32, count: u32) {
        debug_assert!(count <= 32);
        for shift in (0..count).rev() {
            self.range >>= 1;
            if (value >> shift) & 1 != 0 {
                self.low += u64::from(self.range);
            }
            self.normalize();
        }
    }

    pub(crate) fn finish(mut self) -> Vec<u8> {
        // The decoder reads one leading zero and four bytes of `low`.
        for _ in 0..FLUSH_BYTES {
            self.shift_low();
        }
        self.output
    }

    fn normalize(&mut self) {
        while self.range < RANGE_TOP {
            self.range <<= 8;
            self.shift_low();
        }
    }

    fn shift_low(&mut self) {
        // Pending 0xFF bytes wait in `cache_size` because a carry can turn
        // them into 0x00. This is the part everyone gets wrong.
        if (self.low as u32) < 0xFF00_0000 || (self.low >> 32) != 0 {
            let carry = (self.low >> 32) as u8;
            let mut byte = self.cache;
            loop {
                self.output.push(byte.wrapping_add(carry));
                byte = 0xFF;
                self.cache_size -= 1;
                if self.cache_size == 0 {
                    break;
                }
            }
            self.cache = ((self.low as u32) >> 24) as u8;
        }
        self.cache_size += 1;
        self.low = u64::from((self.low as u32) << 8);
    }
}

#[derive(Debug)]
pub(crate) struct Decoder<'a> {
    code: u32,
    range: u32,
    input: &'a [u8],
    position: usize,
}

impl<'a> Decoder<'a> {
    pub(crate) fn new(input: &'a [u8]) -> Result<Self, RangeError> {
        let mut decoder = Self {
            code: 0,
            range: u32::MAX,
            input,
            position: 0,
        };
        for _ in 0..FLUSH_BYTES {
            decoder.code = (decoder.code << 8) | u32::from(decoder.read_byte()?);
        }
        Ok(decoder)
    }

    pub(crate) fn decode_bit(&mut self, prob_zero: &mut u16) -> Result<bool, RangeError> {
        let lower = lower_bound(self.range, *prob_zero);
        let bit = if self.code < lower {
            self.range = lower;
            false
        } else {
            self.code -= lower;
            self.range -= lower;
            true
        };
        update_probability(prob_zero, bit);
        self.normalize()?;
        Ok(bit)
    }

    pub(crate) fn decode_direct_bits(&mut self, count: u32) -> Result<u32, RangeError> {
        debug_assert!(count <= 32);
        let mut value = 0;
        for _ in 0..count {
            self.range >>= 1;
            let bit = if self.code >= self.range {
                self.code -= self.range;
                1
            } else {
                0
            };
            value = (value << 1) | bit;
            self.normalize()?;
        }
        Ok(value)
    }

    fn normalize(&mut self) -> Result<(), RangeError> {
        while self.range < RANGE_TOP {
            self.range <<= 8;
            self.code = (self.code << 8) | u32::from(self.read_byte()?);
        }
        Ok(())
    }

    fn read_byte(&mut self) -> Result<u8, RangeError> {
        let byte = self
            .input
            .get(self.position)
            .copied()
            .ok_or(RangeError::UnexpectedEnd)?;
        self.position += 1;
        Ok(byte)
    }
}

fn lower_bound(range: u32, prob_zero: u16) -> u32 {
    (range >> PROB_BITS) * u32::from(prob_zero)
}

fn update_probability(prob_zero: &mut u16, bit: bool) {
    if bit {
        *prob_zero -= *prob_zero >> MOVE_BITS;
    } else {
        *prob_zero += (PROB_TOTAL - *prob_zero) >> MOVE_BITS;
    }
}

#[cfg(test)]
mod tests;
