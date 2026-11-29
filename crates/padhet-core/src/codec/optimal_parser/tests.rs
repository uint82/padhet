use super::{OptimalParser, PriceModel, Token};
use crate::codec::match_finder::{Match, MatchFinder};

const LITERAL_PRICE: u32 = 8;
const MATCH_BASE_PRICE: u32 = 4;
const DISTANCE_PRICE_DIVISOR: u32 = 64;
const CHEAP_LITERAL: u32 = 1;
const EXPENSIVE_MATCH: u32 = 100;
const LOOKAHEAD: usize = 64;

struct UnitPrices;

impl PriceModel for UnitPrices {
    fn price_literal(&self, _position: usize, _byte: u8) -> u32 {
        LITERAL_PRICE
    }

    fn price_match(&self, _position: usize, length: u32, distance: u32) -> u32 {
        MATCH_BASE_PRICE + length + distance / DISTANCE_PRICE_DIVISOR
    }
}

struct LongMatchPenalty;

impl PriceModel for LongMatchPenalty {
    fn price_literal(&self, _position: usize, _byte: u8) -> u32 {
        LITERAL_PRICE
    }

    fn price_match(&self, _position: usize, length: u32, _distance: u32) -> u32 {
        length * length + MATCH_BASE_PRICE
    }
}

struct ExpensiveMatches;

impl PriceModel for ExpensiveMatches {
    fn price_literal(&self, _position: usize, _byte: u8) -> u32 {
        CHEAP_LITERAL
    }

    fn price_match(&self, _position: usize, _length: u32, _distance: u32) -> u32 {
        EXPENSIVE_MATCH
    }
}

fn parse_with<P, F>(data: &[u8], prices: &P, provide: F, lookahead: usize) -> Vec<Token>
where
    P: PriceModel,
    F: FnMut(usize, &mut Vec<Match>),
{
    let mut tokens = Vec::new();
    OptimalParser::new(data, prices, provide, lookahead).parse(&mut tokens);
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
    let mut tokens = Vec::new();
    OptimalParser::new(data, &prices, provide, 4).parse(&mut tokens);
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
