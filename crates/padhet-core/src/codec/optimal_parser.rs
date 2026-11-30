//! Optimal LZ77 parser.
//!
//! At every step it prices every literal and match reachable within a bounded
//! lookahead, then commits the first token of the cheapest path. A greedy
//! parser would take the longest match now; this one is willing to take a
//! shorter one if it leaves the next position cheaper.
//!
//! Each path keeps its own coder state and recent distances, so a match is
//! priced as a rep exactly when the encoder will code it as one.

use super::match_finder::{MAX_MATCH_LEN, MIN_MATCH_LEN, Match, match_length};
use super::state::CoderState;

const INFINITY: u32 = u32::MAX;

/// Prices are in arbitrary units; only their relative sizes matter.
///
/// The parser calls these while exploring, so a price must depend only on its
/// arguments, not on call order.
pub(crate) trait PriceModel {
    /// Price of coding `byte` as a literal at `position`, coming from `state`.
    fn price_literal(&self, position: usize, byte: u8, state: CoderState) -> u32;

    /// Price of coding a match of `length` bytes at `distance` bytes back,
    /// starting at `position` and coming from `state`.
    fn price_match(&self, position: usize, length: u32, distance: u32, state: CoderState) -> u32;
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
    states: Vec<CoderState>,
    last: usize,
}

impl Frontier {
    fn new(capacity: usize) -> Self {
        Self {
            costs: vec![0; capacity],
            back: vec![None; capacity],
            states: vec![CoderState::new(); capacity],
            last: 0,
        }
    }

    fn reset(&mut self, limit: usize, start: CoderState) {
        self.costs[..=limit].fill(INFINITY);
        self.back[..=limit].fill(None);
        self.costs[0] = 0;
        self.states[0] = start;
        self.last = 0;
    }

    fn relax(&mut self, next: usize, cost: u32, token: Token, state: CoderState) {
        if cost < self.costs[next] {
            self.costs[next] = cost;
            self.back[next] = Some(token);
            self.states[next] = state;
        }
        self.last = self.last.max(next);
    }

    fn backtrack(&self, tokens: &mut Vec<Token>) {
        tokens.clear();
        let mut offset = self.last;
        while offset > 0 {
            let token = self.back[offset].expect("every explored offset has a token");
            tokens.push(token);
            offset -= token.len();
        }
        tokens.reverse();
    }
}

/// Bounded lookahead optimal parser.
///
/// One call to [`OptimalParser::parse_batch`] runs the dynamic program over a
/// whole window and returns every token on the cheapest path through it. The
/// caller encodes the batch with the real model, so the next batch starts with
/// prices that reflect what was actually written.
pub(crate) struct OptimalParser<'a, F> {
    data: &'a [u8],
    lookahead: usize,
    cache: MatchCache<F>,
    frontier: Frontier,
    start: usize,
    limit: usize,
}

impl<'a, F> OptimalParser<'a, F>
where
    F: FnMut(usize, &mut Vec<Match>),
{
    /// Creates a parser over `data`.
    ///
    /// `provide` fills the match buffer for a position with increasing match
    /// lengths, exactly like
    /// [`MatchFinder::find`](super::match_finder::MatchFinder::find). A larger
    /// `lookahead` finds cheaper parses and costs more time.
    pub(crate) fn new(data: &'a [u8], provide: F, lookahead: usize) -> Self {
        assert!(lookahead > 0, "optimal parser lookahead must be positive");
        // One extra slot so the oldest position in the window is not
        // overwritten while the newest is fetched.
        let capacity = lookahead.min(data.len()) + 1;
        Self {
            data,
            lookahead,
            cache: MatchCache::new(provide, capacity),
            frontier: Frontier::new(capacity),
            start: 0,
            limit: 0,
        }
    }

    /// True once every input byte has been parsed.
    pub(crate) fn is_done(&self) -> bool {
        self.start >= self.data.len()
    }

    /// Parses the next window into `tokens`, replacing any previous contents.
    ///
    /// `state` is the coder state at the first byte of the window.
    pub(crate) fn parse_batch<P>(&mut self, prices: &P, state: CoderState, tokens: &mut Vec<Token>)
    where
        P: PriceModel,
    {
        if self.is_done() {
            tokens.clear();
            return;
        }
        self.limit = self.lookahead.min(self.data.len() - self.start);
        self.frontier.reset(self.limit, state);
        for cur in 0..self.limit {
            self.expand(cur, prices);
        }
        self.frontier.backtrack(tokens);
        let covered: usize = tokens.iter().map(|token| token.len()).sum();
        self.start += covered;
    }

    /// Relaxes the literal and the matches that start at `cur`.
    fn expand<P>(&mut self, cur: usize, prices: &P)
    where
        P: PriceModel,
    {
        let cost = self.frontier.costs[cur];
        let state = self.frontier.states[cur];
        self.relax_literal(cur, cost, state, prices);
        self.relax_matches(cur, cost, state, prices);
    }

    fn relax_literal<P>(&mut self, cur: usize, cost: u32, state: CoderState, prices: &P)
    where
        P: PriceModel,
    {
        let position = self.start + cur;
        let byte = self.data[position];
        let price = prices.price_literal(position, byte, state);
        self.frontier.relax(
            cur + 1,
            cost.saturating_add(price),
            Token::Literal(byte),
            state.after_literal(),
        );
    }

    fn relax_matches<P>(&mut self, cur: usize, cost: u32, state: CoderState, prices: &P)
    where
        P: PriceModel,
    {
        let Self {
            data,
            cache,
            frontier,
            start,
            limit,
            ..
        } = self;
        let position = *start + cur;
        let remaining = *limit - cur;
        let step = MatchStep {
            prices,
            position,
            cur,
            cost,
            state,
            limit: remaining,
        };
        step.relax_found(frontier, cache.get(position), remaining);
        step.relax_reps(data, frontier);
    }
}

/// One position in the parse, with everything needed to price a match there.
struct MatchStep<'a, P> {
    prices: &'a P,
    position: usize,
    cur: usize,
    cost: u32,
    state: CoderState,
    limit: usize,
}

impl<P> MatchStep<'_, P>
where
    P: PriceModel,
{
    fn relax_found(&self, frontier: &mut Frontier, matches: &[Match], remaining: usize) {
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
            self.relax_lengths(frontier, covered + 1..=length, matched.distance);
            covered = length;
            if length == remaining as u32 {
                break;
            }
        }
    }

    fn relax_reps(&self, data: &[u8], frontier: &mut Frontier) {
        for rep in 0..self.state.reps.len() {
            self.relax_rep(data, frontier, rep);
        }
    }

    fn relax_lengths(
        &self,
        frontier: &mut Frontier,
        lengths: std::ops::RangeInclusive<u32>,
        distance: u32,
    ) {
        let next_state = state_after_match(self.state, distance);
        for length in lengths {
            let price = self
                .prices
                .price_match(self.position, length, distance, self.state);
            let token = Token::Match { length, distance };
            frontier.relax(
                self.cur + length as usize,
                self.cost.saturating_add(price),
                token,
                next_state,
            );
        }
    }

    /// Relaxes a match at one of the recent distances, if the bytes agree.
    ///
    /// The match finder can miss these: it only reports chains for its own
    /// hash buckets, while a rep is worth using purely because its distance is
    /// already known to the decoder.
    fn relax_rep(&self, data: &[u8], frontier: &mut Frontier, rep: usize) {
        let distance = self.state.reps[rep];
        if distance == 0 || distance as usize > self.position {
            return;
        }
        let limit = self.limit.min(MAX_MATCH_LEN as usize);
        let length = match_length(
            data,
            self.position - distance as usize,
            self.position,
            limit,
        );
        if length >= MIN_MATCH_LEN {
            self.relax_lengths(frontier, MIN_MATCH_LEN..=length, distance);
        }
    }
}

fn state_after_match(state: CoderState, distance: u32) -> CoderState {
    match state.find_rep(distance) {
        Some(rep) => state.after_rep(rep),
        None => state.after_match(distance),
    }
}

#[cfg(test)]
mod tests;
