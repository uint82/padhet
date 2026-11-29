use super::parse;
use crate::codec::match_finder::MatchFinder;
use crate::codec::optimal_parser::Token;

fn parse_data(data: &[u8], depth: usize) -> Vec<Token> {
    let mut finder = MatchFinder::new(data, data.len().max(1), depth);
    let mut tokens = Vec::new();
    parse(data, &mut finder, &mut tokens);
    tokens
}

fn literals(data: &[u8]) -> Vec<Token> {
    data.iter().copied().map(Token::Literal).collect()
}

#[test]
fn empty_input_produces_no_tokens() {
    assert!(parse_data(b"", 4).is_empty());
}

#[test]
fn input_shorter_than_a_match_is_all_literals() {
    assert_eq!(parse_data(b"abc", 4), literals(b"abc"));
}

#[test]
fn first_repeat_is_literals_then_a_match() {
    let mut expected = literals(b"abcd");
    expected.push(Token::Match {
        length: 4,
        distance: 4,
    });
    assert_eq!(parse_data(b"abcdabcd", 4), expected);
}

#[test]
fn takes_the_longest_match() {
    let mut expected = literals(b"abcdef");
    expected.push(Token::Match {
        length: 6,
        distance: 6,
    });
    assert_eq!(parse_data(b"abcdefabcdef", 4), expected);
}

#[test]
fn a_match_covers_the_positions_after_it() {
    let mut expected = literals(b"abcd");
    expected.push(Token::Match {
        length: 8,
        distance: 4,
    });
    assert_eq!(parse_data(b"abcdabcdabcd", 4), expected);
}

#[test]
fn delays_a_short_match_for_a_longer_next_one() {
    let data = b"abcdbcdYefabcdYef";
    let mut expected = literals(&data[..11]);
    expected.push(Token::Match {
        length: 6,
        distance: 7,
    });
    assert_eq!(parse_data(data, 4), expected);
}

#[test]
fn handles_overlapping_matches() {
    let data = vec![b'a'; 16];
    let mut expected = literals(b"a");
    expected.push(Token::Match {
        length: 15,
        distance: 1,
    });
    assert_eq!(parse_data(&data, 4), expected);
}

#[test]
fn clamps_to_the_maximum_match_length() {
    let data = vec![b'a'; 300];
    let mut expected = literals(b"a");
    expected.push(Token::Match {
        length: 273,
        distance: 1,
    });
    expected.push(Token::Match {
        length: 26,
        distance: 1,
    });
    assert_eq!(parse_data(&data, 4), expected);
}
