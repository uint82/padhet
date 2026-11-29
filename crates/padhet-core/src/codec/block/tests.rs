use super::{decode, encode};
use crate::codec::Codec;
use proptest::prelude::*;

const CODECS: [Codec; 3] = [Codec::Store, Codec::Fast, Codec::Balanced];

fn decode_round_trip(data: &[u8], codec: Codec) -> Vec<u8> {
    let encoded = encode(data, codec);
    decode(&encoded, data.len(), codec).unwrap()
}

fn round_trip(data: &[u8], codec: Codec) {
    assert_eq!(decode_round_trip(data, codec).as_slice(), data, "{codec:?}");
}

fn round_trip_every_codec(data: &[u8]) {
    for codec in CODECS {
        round_trip(data, codec);
    }
}

fn check_round_trip(data: &[u8]) -> Result<(), TestCaseError> {
    for codec in CODECS {
        let decoded = decode_round_trip(data, codec);
        prop_assert_eq!(decoded.as_slice(), data, "{:?}", codec);
    }
    Ok(())
}

fn random_bytes(seed: u64, length: usize) -> Vec<u8> {
    let mut state = seed;
    (0..length)
        .map(|_| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 56) as u8
        })
        .collect()
}

#[test]
fn round_trips_empty_input() {
    round_trip_every_codec(b"");
}

#[test]
fn round_trips_one_byte() {
    round_trip_every_codec(b"a");
}

#[test]
fn round_trips_short_text() {
    round_trip_every_codec(b"the quick brown fox jumps over the lazy dog");
}

#[test]
fn round_trips_repeated_data() {
    round_trip_every_codec(&vec![b'a'; 10_000]);
}

#[test]
fn round_trips_a_repeating_pattern() {
    let data: Vec<u8> = b"abcd".iter().copied().cycle().take(10_000).collect();
    round_trip_every_codec(&data);
}

#[test]
fn round_trips_deterministic_noise() {
    round_trip_every_codec(&random_bytes(7, 4096));
}

#[test]
fn round_trips_a_long_distance() {
    let data: Vec<u8> = (0..512).map(|index| (index * 37) as u8).collect();
    round_trip_every_codec(&data);
}

#[test]
fn round_trips_every_short_length() {
    for length in 0..64 {
        round_trip_every_codec(&random_bytes(length as u64, length));
    }
}

#[test]
fn decodes_exactly_the_declared_length() {
    let data = b"abcdefghijklmnopqrstuvwxyz0123456789";
    for codec in [Codec::Fast, Codec::Balanced] {
        let encoded = encode(data, codec);
        assert_eq!(
            decode(&encoded, 10, codec).unwrap(),
            &data[..10],
            "{codec:?}"
        );
    }
}

#[test]
fn rejects_an_empty_payload_for_nonempty_output() {
    for codec in CODECS {
        assert!(decode(&[], 10, codec).is_err(), "{codec:?}");
    }
}

#[test]
fn rejects_a_truncated_payload() {
    let data = random_bytes(3, 1000);
    for codec in CODECS {
        let encoded = encode(&data, codec);
        assert!(
            decode(&encoded[..encoded.len() / 2], data.len(), codec).is_err(),
            "{codec:?}"
        );
    }
}

#[test]
fn encoding_is_deterministic() {
    let data = random_bytes(5, 1000);
    for codec in CODECS {
        assert_eq!(encode(&data, codec), encode(&data, codec), "{codec:?}");
    }
}

#[test]
fn fast_mode_compresses_repeated_data() {
    let data = vec![b'a'; 10_000];
    assert!(encode(&data, Codec::Fast).len() < data.len());
}

#[test]
fn round_trips_a_repeated_large_pattern() {
    let pattern = random_bytes(13, 4096);
    let mut data = pattern.clone();
    data.extend_from_slice(&pattern);
    round_trip_every_codec(&data);
}

#[test]
fn round_trips_a_mixed_large_input() {
    let mut data = random_bytes(17, 32 * 1024);
    data.extend_from_slice(b"the quick brown fox jumps over the lazy dog");
    data.extend_from_slice(&random_bytes(19, 32 * 1024));
    round_trip_every_codec(&data);
}

proptest! {
    #[test]
    fn round_trips_arbitrary_bytes(data in prop::collection::vec(any::<u8>(), 0..=4096)) {
        check_round_trip(&data)?;
    }
}

proptest! {
    #[test]
    fn round_trips_repetitive_bytes(
        data in prop::collection::vec(prop::sample::select(&b"ab"[..]), 0..=256)
    ) {
        check_round_trip(&data)?;
    }
}

proptest! {
    // Balanced mode dominates the runtime, so the large case count stays low.
    #![proptest_config(ProptestConfig::with_cases(2))]
    #[test]
    fn round_trips_large_inputs(data in prop::collection::vec(any::<u8>(), 0..=1 << 20)) {
        check_round_trip(&data)?;
    }
}
