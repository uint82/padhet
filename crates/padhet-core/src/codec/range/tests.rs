use super::*;

const HALF: u16 = PROB_TOTAL / 2;

fn encode_bits(bits: &[bool], mut prob_zero: u16) -> Vec<u8> {
    let mut encoder = Encoder::new();
    for &bit in bits {
        encoder.encode_bit(&mut prob_zero, bit);
    }
    encoder.finish()
}

fn decode_bits(bytes: &[u8], count: usize, mut prob_zero: u16) -> Result<Vec<bool>, RangeError> {
    let mut decoder = Decoder::new(bytes)?;
    let mut bits = Vec::with_capacity(count);
    for _ in 0..count {
        bits.push(decoder.decode_bit(&mut prob_zero)?);
    }
    Ok(bits)
}

fn random_bits(seed: u64, count: usize) -> Vec<bool> {
    let mut state = seed;
    (0..count)
        .map(|_| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            state >> 63 != 0
        })
        .collect()
}

#[test]
fn empty_stream_encodes_to_five_zero_bytes() {
    assert_eq!(Encoder::new().finish(), vec![0; FLUSH_BYTES]);
}

#[test]
fn decoder_rejects_empty_input() {
    assert!(matches!(Decoder::new(&[]), Err(RangeError::UnexpectedEnd)));
}

#[test]
fn decoder_rejects_input_shorter_than_five_bytes() {
    assert!(matches!(
        Decoder::new(&[0; FLUSH_BYTES - 1]),
        Err(RangeError::UnexpectedEnd)
    ));
}

#[test]
fn round_trips_a_zero_bit() {
    let bits = vec![false];
    let encoded = encode_bits(&bits, HALF);
    assert_eq!(decode_bits(&encoded, bits.len(), HALF).unwrap(), bits);
}

#[test]
fn round_trips_a_one_bit() {
    let bits = vec![true];
    let encoded = encode_bits(&bits, HALF);
    assert_eq!(decode_bits(&encoded, bits.len(), HALF).unwrap(), bits);
}

#[test]
fn round_trips_all_zero_bits() {
    let bits = vec![false; 1000];
    let encoded = encode_bits(&bits, HALF);
    assert_eq!(decode_bits(&encoded, bits.len(), HALF).unwrap(), bits);
}

#[test]
fn round_trips_all_one_bits() {
    let bits = vec![true; 1000];
    let encoded = encode_bits(&bits, HALF);
    assert_eq!(decode_bits(&encoded, bits.len(), HALF).unwrap(), bits);
}

#[test]
fn round_trips_alternating_bits() {
    let bits: Vec<bool> = (0..1000).map(|index| index % 2 == 0).collect();
    let encoded = encode_bits(&bits, HALF);
    assert_eq!(decode_bits(&encoded, bits.len(), HALF).unwrap(), bits);
}

#[test]
fn round_trips_random_bits() {
    let bits = random_bits(1, 10_000);
    let encoded = encode_bits(&bits, HALF);
    assert_eq!(decode_bits(&encoded, bits.len(), HALF).unwrap(), bits);
}

#[test]
fn round_trips_at_probability_one() {
    let bits = vec![true; 100];
    let encoded = encode_bits(&bits, 1);
    assert_eq!(decode_bits(&encoded, bits.len(), 1).unwrap(), bits);
}

#[test]
fn round_trips_at_probability_two_thousand_forty_seven() {
    let bits = vec![false; 100];
    let encoded = encode_bits(&bits, PROB_TOTAL - 1);
    assert_eq!(
        decode_bits(&encoded, bits.len(), PROB_TOTAL - 1).unwrap(),
        bits
    );
}

#[test]
fn carries_propagate_across_bytes() {
    let bits = vec![true; 10_000];
    let encoded = encode_bits(&bits, 1);
    assert_eq!(decode_bits(&encoded, bits.len(), 1).unwrap(), bits);
}

#[test]
fn round_trips_direct_bits() {
    let cases = [(0, 0), (0, 1), (1, 1), (0xFFFF_FFFF, 32), (0xDEAD_BEEF, 32)];
    let mut encoder = Encoder::new();
    for &(value, count) in &cases {
        encoder.encode_direct_bits(value, count);
    }
    let encoded = encoder.finish();
    let mut decoder = Decoder::new(&encoded).unwrap();
    for &(value, count) in &cases {
        assert_eq!(decoder.decode_direct_bits(count).unwrap(), value);
    }
}

#[test]
fn round_trips_mixed_model_and_direct_bits() {
    let bits = random_bits(7, 500);
    let mut prob_zero = HALF;
    let mut encoder = Encoder::new();
    for &bit in &bits {
        encoder.encode_bit(&mut prob_zero, bit);
    }
    encoder.encode_direct_bits(0xDEAD_BEEF, 32);
    for &bit in &bits {
        encoder.encode_bit(&mut prob_zero, bit);
    }
    let encoded = encoder.finish();

    let mut decoder = Decoder::new(&encoded).unwrap();
    let mut prob_zero = HALF;
    let mut decoded = Vec::with_capacity(bits.len() * 2);
    for _ in 0..bits.len() {
        decoded.push(decoder.decode_bit(&mut prob_zero).unwrap());
    }
    assert_eq!(decoder.decode_direct_bits(32).unwrap(), 0xDEAD_BEEF);
    for _ in 0..bits.len() {
        decoded.push(decoder.decode_bit(&mut prob_zero).unwrap());
    }
    let mut expected = bits.clone();
    expected.extend_from_slice(&bits);
    assert_eq!(decoded, expected);
}

#[test]
fn decoder_rejects_a_truncated_stream() {
    let bits = random_bits(2, 1000);
    let encoded = encode_bits(&bits, HALF);
    let truncated = &encoded[..FLUSH_BYTES];
    assert!(matches!(
        decode_bits(truncated, bits.len(), HALF),
        Err(RangeError::UnexpectedEnd)
    ));
}

#[test]
fn first_byte_is_zero() {
    let encoded = encode_bits(&random_bits(3, 100), HALF);
    assert_eq!(encoded[0], 0);
}

#[test]
fn encoding_is_deterministic() {
    let bits = random_bits(4, 1000);
    assert_eq!(encode_bits(&bits, HALF), encode_bits(&bits, HALF));
}
