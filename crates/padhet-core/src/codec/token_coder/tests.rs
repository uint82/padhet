use super::{TokenModel, TokenPrices};
use crate::codec::CodecError;
use crate::codec::optimal_parser::{PriceModel, Token};
use crate::codec::range::{Decoder, Encoder};
use crate::codec::state::CoderState;

fn encode_tokens(tokens: &[Token], data: &[u8]) -> Vec<u8> {
    let mut model = TokenModel::new();
    let mut encoder = Encoder::new();
    let mut position = 0;
    for &token in tokens {
        model.encode(&mut encoder, token, position, data);
        position += token.len();
    }
    encoder.finish()
}

fn decode_tokens(encoded: &[u8], raw_len: usize) -> Result<Vec<Token>, CodecError> {
    let mut model = TokenModel::new();
    let mut decoder = Decoder::new(encoded)?;
    let mut output = Vec::with_capacity(raw_len);
    let mut tokens = Vec::new();
    while output.len() < raw_len {
        let token = model.decode(&mut decoder, &output)?;
        match token {
            Token::Literal(byte) => output.push(byte),
            Token::Match { length, distance } => {
                for _ in 0..length {
                    output.push(output[output.len() - distance as usize]);
                }
            }
        }
        tokens.push(token);
    }
    Ok(tokens)
}

fn round_trip(tokens: &[Token], data: &[u8]) {
    let encoded = encode_tokens(tokens, data);
    assert_eq!(decode_tokens(&encoded, data.len()).unwrap(), tokens);
}

fn literals(data: &[u8]) -> Vec<Token> {
    data.iter().copied().map(Token::Literal).collect()
}

#[test]
fn round_trips_literals() {
    let data = b"hello";
    round_trip(&literals(data), data);
}

#[test]
fn round_trips_a_match_and_a_matched_literal() {
    let data = b"abcdabcde";
    let mut tokens = literals(&data[..4]);
    tokens.push(Token::Match {
        length: 4,
        distance: 4,
    });
    tokens.push(Token::Literal(b'e'));
    round_trip(&tokens, data);
}

#[test]
fn round_trips_rep0() {
    let data = b"abcdabcdabcd";
    let mut tokens = literals(&data[..4]);
    tokens.push(Token::Match {
        length: 4,
        distance: 4,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 4,
    });
    round_trip(&tokens, data);
}

#[test]
fn round_trips_a_distance_one_match() {
    let data = b"aaaaaa";
    let tokens = vec![
        Token::Literal(b'a'),
        Token::Match {
            length: 5,
            distance: 1,
        },
    ];
    round_trip(&tokens, data);
}

#[test]
fn round_trips_rep1() {
    let data = b"abcdabcdabcdabcd";
    let mut tokens = literals(&data[..4]);
    tokens.push(Token::Match {
        length: 4,
        distance: 4,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 8,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 4,
    });
    round_trip(&tokens, data);
}

#[test]
fn round_trips_rep2() {
    let data = b"abcdabcdabcdabcdabcd";
    let mut tokens = literals(&data[..4]);
    tokens.push(Token::Match {
        length: 4,
        distance: 4,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 8,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 12,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 4,
    });
    round_trip(&tokens, data);
}

#[test]
fn round_trips_rep3() {
    let data = b"abcdabcdabcdabcddddd";
    let mut tokens = literals(&data[..4]);
    tokens.push(Token::Match {
        length: 4,
        distance: 4,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 8,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 12,
    });
    tokens.push(Token::Match {
        length: 4,
        distance: 1,
    });
    round_trip(&tokens, data);
}

#[test]
fn round_trips_a_special_distance() {
    let data: Vec<u8> = (0..256).map(|index| (index % 128) as u8).collect();
    let mut tokens = literals(&data[..128]);
    tokens.push(Token::Match {
        length: 128,
        distance: 128,
    });
    round_trip(&tokens, &data);
}

#[test]
fn round_trips_a_long_distance() {
    let data: Vec<u8> = (0..512).map(|index| (index * 37) as u8).collect();
    let mut tokens = literals(&data[..256]);
    tokens.push(Token::Match {
        length: 200,
        distance: 256,
    });
    tokens.extend(literals(&data[456..]));
    round_trip(&tokens, &data);
}

#[test]
fn round_trips_the_maximum_match_length() {
    let pattern: Vec<u8> = (0..273).map(|index| (index * 7) as u8).collect();
    let mut data = pattern.clone();
    data.extend_from_slice(&pattern);
    let mut tokens = literals(&pattern);
    tokens.push(Token::Match {
        length: 273,
        distance: 273,
    });
    round_trip(&tokens, &data);
}

#[test]
fn a_near_match_is_cheaper_than_a_far_match() {
    let data = b"abcdabcdabcd";
    let model = TokenModel::new();
    let prices = TokenPrices::new(&model, data);
    let state = CoderState::new();
    assert!(prices.price_match(8, 4, 4, state) < prices.price_match(8, 4, 100, state));
}

#[test]
fn literal_prices_are_positive() {
    let data = b"hello";
    let model = TokenModel::new();
    let prices = TokenPrices::new(&model, data);
    let state = CoderState::new();
    assert!(prices.price_literal(0, b'h', state) > 0);
    assert!(prices.price_literal(4, b'o', state) > 0);
}

#[test]
fn round_trips_a_mid_length_match() {
    let pattern = b"abcdefghijkl";
    let mut data = pattern.to_vec();
    data.extend_from_slice(pattern);
    let mut tokens = literals(pattern);
    tokens.push(Token::Match {
        length: 12,
        distance: 12,
    });
    round_trip(&tokens, &data);
}

#[test]
fn length_model_round_trips_every_symbol() {
    use super::length::LengthModel;

    let symbols: Vec<u32> = (0..=269).collect();
    let mut model = LengthModel::new();
    let mut encoder = Encoder::new();
    for &symbol in &symbols {
        model.encode(&mut encoder, 0, symbol);
    }
    let encoded = encoder.finish();

    let mut model = LengthModel::new();
    let mut decoder = Decoder::new(&encoded).unwrap();
    for &symbol in &symbols {
        assert_eq!(model.decode(&mut decoder, 0).unwrap(), symbol);
    }
}

#[test]
fn distance_model_round_trips_many_distances() {
    use super::distance::DistanceModel;

    let distances: Vec<u32> = (1..=1024).chain([u32::MAX - 1, u32::MAX]).collect();
    let mut model = DistanceModel::new();
    let mut encoder = Encoder::new();
    for &distance in &distances {
        model.encode(&mut encoder, 4, distance);
    }
    let encoded = encoder.finish();

    let mut model = DistanceModel::new();
    let mut decoder = Decoder::new(&encoded).unwrap();
    for &distance in &distances {
        assert_eq!(model.decode(&mut decoder, 4).unwrap(), distance);
    }
}
