//! Optimal LZ77 parser.
//!
//! At every step it prices every literal and match reachable within a bounded
//! lookahead, then commits the first token of the cheapest path. A greedy
//! parser would take the longest match now; this one is willing to take a
//! shorter one if it leaves the next position cheaper.
//!
//! Rep matches are not modelled. The parser emits plain matches, and the block
//! codec can still encode a match whose distance equals a recent distance as a
//! rep.

use super::match_finder::{MIN_MATCH_LEN, Match};

const INFINITY: u32 = u32::MAX;

/// Prices are in arbitrary units; only their relative sizes matter.
///
/// The parser calls these while exploring, so a price must depend only on its
/// arguments, not on call order.
pub(crate) trait PriceModel {
    /// Price of coding `byte` as a literal at `position`.
    fn price_literal(&self, position: usize, byte: u8) -> u32;

    /// Price of coding a match of `length` bytes at `distance` bytes back,
    /// starting at `position`.
    fn price_match(&self, position: usize, length: u32, distance: u32) -> u32;
}

/// One step of the parsed stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Token {
    Literal(u8),
    Match { length: u32, distance: u32 },
}

impl Token {
    /// Number of input bytes the token covers.
    pub(crate) fn len(self) -> usize {
        match self {
            Self::Literal(_) => 1,
            Self::Match { length, .. } => length as usize,
        }
    }
}

/// Fetches matches lazily and keeps the recent ones around.
///
/// The match finder wants positions in increasing order exactly once, so the
/// cache is also what turns the DP's random access into sequential provider
/// calls.
struct MatchCache<F> {
    provide: F,
    slots: Vec<Vec<Match>>,
    fetched_until: usize,
}

impl<F> MatchCache<F>
where
    F: FnMut(usize, &mut Vec<Match>),
{
    fn new(provide: F, capacity: usize) -> Self {
        Self {
            provide,
            slots: vec![Vec::new(); capacity],
            fetched_until: 0,
        }
    }

    fn get(&mut self, position: usize) -> &[Match] {
        self.fetch_through(position);
        &self.slots[position % self.slots.len()]
    }

    fn fetch_through(&mut self, position: usize) {
        while self.fetched_until <= position {
            let current = self.fetched_until;
            let slot = current % self.slots.len();
            self.slots[slot].clear();
            (self.provide)(current, &mut self.slots[slot]);
            self.fetched_until += 1;
        }
    }
}

/// Dynamic programming table for one parse step.
struct Frontier {
    costs: Vec<u32>,
    back: Vec<Option<Token>>,
    last: usize,
}

impl Frontier {
    fn new(capacity: usize) -> Self {
        Self {
            costs: vec![0; capacity],
            back: vec![None; capacity],
            last: 0,
        }
    }

    fn reset(&mut self, limit: usize) {
        self.costs[..=limit].fill(INFINITY);
        self.back[..=limit].fill(None);
        self.costs[0] = 0;
        self.last = 0;
    }

    fn relax(&mut self, next: usize, cost: u32, token: Token) {
        if cost < self.costs[next] {
            self.costs[next] = cost;
            self.back[next] = Some(token);
        }
        self.last = self.last.max(next);
    }

    fn backtrack(&self) -> Token {
        let mut offset = self.last;
        loop {
            let token = self.back[offset].expect("every explored offset has a token");
            if offset == token.len() {
                return token;
            }
            offset -= token.len();
        }
    }
}

/// Bounded lookahead optimal parser.
pub(crate) struct OptimalParser<'a, P, F> {
    data: &'a [u8],
    prices: &'a P,
    lookahead: usize,
    cache: MatchCache<F>,
    frontier: Frontier,
    start: usize,
    limit: usize,
}

impl<'a, P, F> OptimalParser<'a, P, F>
where
    P: PriceModel,
    F: FnMut(usize, &mut Vec<Match>),
{
    /// Creates a parser over `data`.
    ///
    /// `provide` fills the match buffer for a position with increasing match
    /// lengths, exactly like
    /// [`MatchFinder::find`](super::match_finder::MatchFinder::find). A larger
    /// `lookahead` finds cheaper parses and costs more time.
    pub(crate) fn new(data: &'a [u8], prices: &'a P, provide: F, lookahead: usize) -> Self {
        assert!(lookahead > 0, "optimal parser lookahead must be positive");
        // One extra slot so the oldest position in the window is not
        // overwritten while the newest is fetched.
        let capacity = lookahead + 1;
        Self {
            data,
            prices,
            lookahead,
            cache: MatchCache::new(provide, capacity),
            frontier: Frontier::new(capacity),
            start: 0,
            limit: 0,
        }
    }

    /// Parses the whole input into `tokens`, replacing any previous contents.
    pub(crate) fn parse(mut self, tokens: &mut Vec<Token>) {
        tokens.clear();
        while self.start < self.data.len() {
            self.reset();
            self.expand(0);
            let mut cur = 1;
            // `last` can grow while we expand, so this is not a fixed range.
            while cur < self.frontier.last {
                self.expand(cur);
                cur += 1;
            }
            let token = self.frontier.backtrack();
            tokens.push(token);
            self.start += token.len();
        }
    }

    fn reset(&mut self) {
        self.limit = self.lookahead.min(self.data.len() - self.start);
        self.frontier.reset(self.limit);
    }

    /// Relaxes the literal and the matches that start at `cur`.
    fn expand(&mut self, cur: usize) {
        let cost = self.frontier.costs[cur];
        self.relax_literal(cur, cost);
        self.relax_matches(cur, cost);
    }

    fn relax_literal(&mut self, cur: usize, cost: u32) {
        let position = self.start + cur;
        let byte = self.data[position];
        let price = self.prices.price_literal(position, byte);
        self.frontier
            .relax(cur + 1, cost.saturating_add(price), Token::Literal(byte));
    }

    fn relax_matches(&mut self, cur: usize, cost: u32) {
        let Self {
            cache,
            frontier,
            prices,
            start,
            limit,
            ..
        } = self;
        let position = *start + cur;
        let remaining = *limit - cur;
        let matches = cache.get(position);
        let mut covered = MIN_MATCH_LEN - 1;
        for matched in matches {
            let length = matched.length.min(remaining as u32);
            if length <= covered {
                continue;
            }
            // Matches arrive shortest first, so the previous match is closer.
            // If a closer match is no more expensive, it already covers the
            // shorter lengths at least as cheaply; only the new lengths need
            // this distance.
            for next_length in covered + 1..=length {
                let price = prices.price_match(position, next_length, matched.distance);
                let token = Token::Match {
                    length: next_length,
                    distance: matched.distance,
                };
                frontier.relax(
                    cur + next_length as usize,
                    cost.saturating_add(price),
                    token,
                );
            }
            covered = length;
            if length == remaining as u32 {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests;
