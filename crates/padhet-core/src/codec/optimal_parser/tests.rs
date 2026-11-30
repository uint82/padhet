use super::{OptimalParser, PriceModel, Token};
use crate::codec::match_finder::{Match, MatchFinder};
use crate::codec::state::CoderState;

const LITERAL_PRICE: u32 = 8;
const MATCH_BASE_PRICE: u32 = 4;
const DISTANCE_PRICE_DIVISOR: u32 = 64;
const CHEAP_LITERAL: u32 = 1;
const EXPENSIVE_MATCH: u32 = 100;
const LOOKAHEAD: usize = 64;

struct UnitPrices;

impl PriceModel for UnitPrices {
    fn price_literal(&self, _position: usize, _byte: u8, _state: CoderState) -> u32 {
        LITERAL_PRICE
    }

    fn price_match(&self, _position: usize, length: u32, distance: u32, _state: CoderState) -> u32 {
        MATCH_BASE_PRICE + length + distance / DISTANCE_PRICE_DIVISOR
    }
}

struct LongMatchPenalty;

impl PriceModel for LongMatchPenalty {
    fn price_literal(&self, _position: usize, _byte: u8, _state: CoderState) -> u32 {
        LITERAL_PRICE
    }

    fn price_match(
        &self,
        _position: usize,
        length: u32,
        _distance: u32,
        _state: CoderState,
    ) -> u32 {
        length * length + MATCH_BASE_PRICE
    }
}

struct ExpensiveMatches;

impl PriceModel for ExpensiveMatches {
    fn price_literal(&self, _position: usize, _byte: u8, _state: CoderState) -> u32 {
        CHEAP_LITERAL
    }

    fn price_match(
        &self,
        _position: usize,
        _length: u32,
        _distance: u32,
        _state: CoderState,
    ) -> u32 {
        EXPENSIVE_MATCH
    }
}

fn parse_with<P, F>(data: &[u8], prices: &P, provide: F, lookahead: usize) -> Vec<Token>
where
    P: PriceModel,
    F: FnMut(usize, &mut Vec<Match>),
{
    let mut parser = OptimalParser::new(data, provide, lookahead);
    let mut tokens = Vec::new();
    let mut batch = Vec::new();
    while !parser.is_done() {
        parser.parse_batch(prices, CoderState::new(), &mut batch);
        tokens.extend_from_slice(&batch);
    }
    tokens
}

fn expand_tokens(tokens: &[Token], data: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(data.len());
    for &token in tokens {
        match token {
            Token::Literal(byte) => output.push(byte),
            Token::Match { length, distance } => {
                for _ in 0..length {
                    output.push(output[output.len() - distance as usize]);
                }
            }
        }
    }
    output
}

#[test]
fn empty_input_parses_to_no_tokens() {
    let tokens = parse_with(b"", &UnitPrices, |_position, _matches| {}, LOOKAHEAD);
    assert!(tokens.is_empty());
}

#[test]
fn a_batch_without_matches_covers_the_whole_lookahead() {
    let data = vec![b'a'; 3 * LOOKAHEAD];
    let mut parser = OptimalParser::new(&data, |_position, _matches| {}, LOOKAHEAD);
    let mut batch = Vec::new();
    parser.parse_batch(&UnitPrices, CoderState::new(), &mut batch);
    let covered: usize = batch.iter().map(|token| token.len()).sum();
    assert_eq!(covered, LOOKAHEAD);
}

#[test]
fn input_without_matches_parses_to_literals() {
    let tokens = parse_with(b"abc", &UnitPrices, |_position, _matches| {}, LOOKAHEAD);
    assert_eq!(
        tokens,
        vec![
            Token::Literal(b'a'),
            Token::Literal(b'b'),
            Token::Literal(b'c')
        ]
    );
}

#[test]
fn a_match_cheaper_than_its_literals_is_chosen() {
    let data = b"abcdabcd";
    let provide = |position: usize, matches: &mut Vec<Match>| {
        if position == 4 {
            matches.push(Match {
                length: 4,
                distance: 4,
            });
        }
    };
    let tokens = parse_with(data, &UnitPrices, provide, LOOKAHEAD);
    assert_eq!(
        tokens,
        vec![
            Token::Literal(b'a'),
            Token::Literal(b'b'),
            Token::Literal(b'c'),
            Token::Literal(b'd'),
            Token::Match {
                length: 4,
                distance: 4,
            },
        ]
    );
}

#[test]
fn two_short_matches_beat_one_long_match() {
    let data = b"abcdabcdabcd";
    let provide = |position: usize, matches: &mut Vec<Match>| match position {
        4 => {
            matches.push(Match {
                length: 4,
                distance: 4,
            });
            matches.push(Match {
                length: 8,
                distance: 4,
            });
        }
        8 => matches.push(Match {
            length: 4,
            distance: 4,
        }),
        _ => {}
    };
    let tokens = parse_with(data, &LongMatchPenalty, provide, LOOKAHEAD);
    assert_eq!(
        tokens,
        vec![
            Token::Literal(b'a'),
            Token::Literal(b'b'),
            Token::Literal(b'c'),
            Token::Literal(b'd'),
            Token::Match {
                length: 4,
                distance: 4,
            },
            Token::Match {
                length: 4,
                distance: 4,
            },
        ]
    );
}

#[test]
fn an_expensive_match_is_skipped_for_literals() {
    let data = b"abcdabcd";
    let provide = |position: usize, matches: &mut Vec<Match>| {
        if position == 4 {
            matches.push(Match {
                length: 4,
                distance: 4,
            });
        }
    };
    let tokens = parse_with(data, &ExpensiveMatches, provide, LOOKAHEAD);
    assert_eq!(
        tokens,
        data.iter().copied().map(Token::Literal).collect::<Vec<_>>()
    );
}

#[test]
fn lookahead_caps_the_first_match_length() {
    let data = b"abcdabcdabcd";
    let provide = |position: usize, matches: &mut Vec<Match>| {
        if position == 0 {
            matches.push(Match {
                length: 12,
                distance: 4,
            });
        }
    };
    let tokens = parse_with(data, &UnitPrices, provide, 8);
    assert_eq!(
        tokens,
        vec![
            Token::Match {
                length: 8,
                distance: 4,
            },
            Token::Literal(b'a'),
            Token::Literal(b'b'),
            Token::Literal(b'c'),
            Token::Literal(b'd'),
        ]
    );
}

#[test]
fn lookahead_that_covers_the_match_keeps_it_whole() {
    let data = b"abcdabcdabcd";
    let provide = |position: usize, matches: &mut Vec<Match>| {
        if position == 0 {
            matches.push(Match {
                length: 12,
                distance: 4,
            });
        }
    };
    let tokens = parse_with(data, &UnitPrices, provide, 12);
    assert_eq!(
        tokens,
        vec![Token::Match {
            length: 12,
            distance: 4,
        }]
    );
}

#[test]
fn provider_is_called_once_per_position_in_order() {
    let data = b"abcdefgh";
    let prices = UnitPrices;
    let mut calls = Vec::new();
    let provide = |position: usize, _matches: &mut Vec<Match>| calls.push(position);
    let mut parser = OptimalParser::new(data, provide, 4);
    let mut tokens = Vec::new();
    while !parser.is_done() {
        parser.parse_batch(&prices, CoderState::new(), &mut tokens);
    }
    assert_eq!(calls, (0..data.len()).collect::<Vec<_>>());
}

#[test]
fn real_match_finder_tokens_rebuild_the_input() {
    let data = b"the quick brown fox jumps over the lazy dog the quick brown fox";
    let prices = UnitPrices;
    let mut finder = MatchFinder::new(data, 1 << 16, 16);
    let provide = |position: usize, matches: &mut Vec<Match>| finder.find(position, matches);
    let tokens = parse_with(data, &prices, provide, LOOKAHEAD);
    assert_eq!(expand_tokens(&tokens, data).as_slice(), data.as_slice());
}
