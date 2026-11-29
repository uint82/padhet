//! Greedy LZ77 parser with a one step lazy match.
//!
//! The finder reports matches shortest first, so the last one is the longest.
//! At each position the parser takes that match unless the next position has
//! a longer one; in that case it emits a literal and takes the next match.
//!
//! The finder expects every position exactly once and in order. The parser
//! calls `find` for the positions it examines and `skip` for the positions
//! covered by a committed match.

use crate::codec::match_finder::{Match, MatchFinder};
use crate::codec::optimal_parser::Token;

pub(crate) fn parse(data: &[u8], finder: &mut MatchFinder<'_>, tokens: &mut Vec<Token>) {
    tokens.clear();
    let mut state = ParseState::new();
    while state.position < data.len() {
        state.advance(data, finder, tokens);
    }
}

struct ParseState {
    position: usize,
    current: Vec<Match>,
    next: Vec<Match>,
    has_next: bool,
}

impl ParseState {
    fn new() -> Self {
        Self {
            position: 0,
            current: Vec::new(),
            next: Vec::new(),
            has_next: false,
        }
    }

    fn advance(&mut self, data: &[u8], finder: &mut MatchFinder<'_>, tokens: &mut Vec<Token>) {
        self.load_current(finder);
        let Some(current) = longest(&self.current) else {
            self.emit_literal(data, tokens);
            return;
        };
        self.fetch_next(data, finder);
        if self.has_next && longest(&self.next).is_some_and(|next| next.length > current.length) {
            self.emit_literal(data, tokens);
            return;
        }
        self.emit_match(current, finder, tokens);
    }

    fn load_current(&mut self, finder: &mut MatchFinder<'_>) {
        if self.has_next {
            std::mem::swap(&mut self.current, &mut self.next);
            self.has_next = false;
        } else {
            finder.find(self.position, &mut self.current);
        }
    }

    fn fetch_next(&mut self, data: &[u8], finder: &mut MatchFinder<'_>) {
        if self.position + 1 < data.len() {
            finder.find(self.position + 1, &mut self.next);
            self.has_next = true;
        }
    }

    fn emit_literal(&mut self, data: &[u8], tokens: &mut Vec<Token>) {
        tokens.push(Token::Literal(data[self.position]));
        self.position += 1;
    }

    fn emit_match(
        &mut self,
        matched: Match,
        finder: &mut MatchFinder<'_>,
        tokens: &mut Vec<Token>,
    ) {
        tokens.push(Token::Match {
            length: matched.length,
            distance: matched.distance,
        });
        let end = self.position + matched.length as usize;
        // The lazy check already fetched the next position.
        for skipped in self.position + 2..end {
            finder.skip(skipped);
        }
        self.position = end;
        self.has_next = false;
    }
}

fn longest(matches: &[Match]) -> Option<Match> {
    matches.last().copied()
}

#[cfg(test)]
mod tests;
