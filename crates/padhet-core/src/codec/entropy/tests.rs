use super::*;

const HALF: u16 = PROB_TOTAL / 2;

fn encode_symbols<const N: usize>(
    symbols: &[u32],
    bits: u32,
    reverse: bool,
) -> (Vec<u8>, BitTree<N>) {
    let mut tree = BitTree::<N>::new(bits);
    let mut encoder = Encoder::new();
    for &symbol in symbols {
        if reverse {
            tree.reverse_encode(&mut encoder, symbol);
        } else {
            tree.encode(&mut encoder, symbol);
        }
    }
    (encoder.finish(), tree)
}

fn decode_symbols<const N: usize>(
    encoded: &[u8],
    count: usize,
    bits: u32,
    reverse: bool,
) -> Vec<u32> {
    let mut tree = BitTree::<N>::new(bits);
    let mut decoder = Decoder::new(encoded).unwrap();
    (0..count)
        .map(|_| {
            if reverse {
                tree.reverse_decode(&mut decoder).unwrap()
            } else {
                tree.decode(&mut decoder).unwrap()
            }
        })
        .collect()
}

#[test]
fn balanced_model_prices_a_bit_near_one() {
    let model = BitModel::new();
    assert!((DIRECT_BIT_PRICE..=DIRECT_BIT_PRICE + 1).contains(&model.price(false)));
    assert!((DIRECT_BIT_PRICE..=DIRECT_BIT_PRICE + 1).contains(&model.price(true)));
}

#[test]
fn certain_bits_are_almost_free() {
    let mut model = BitModel::new();
    model.prob_zero = PROB_TOTAL - 1;
    assert_eq!(model.price(false), 1);
    model.prob_zero = 1;
    assert_eq!(model.price(true), 1);
}

#[test]
fn a_likely_bit_is_cheaper_than_an_unlikely_one() {
    let mut model = BitModel::new();
    model.prob_zero = PROB_TOTAL - 1;
    assert!(model.price(false) < model.price(true));
}

#[test]
fn bit_tree_round_trips_symbols() {
    let symbols = [0, 1, 7, 8, 31, 63];
    let (encoded, _) = encode_symbols::<64>(&symbols, 6, false);
    assert_eq!(
        decode_symbols::<64>(&encoded, symbols.len(), 6, false),
        symbols
    );
}

#[test]
fn reverse_bit_tree_round_trips_symbols() {
    let symbols = [0, 1, 2, 3, 15, 16, 255];
    let (encoded, _) = encode_symbols::<256>(&symbols, 8, true);
    assert_eq!(
        decode_symbols::<256>(&encoded, symbols.len(), 8, true),
        symbols
    );
}

#[test]
fn a_fresh_tree_prices_every_symbol_near_one_bit_per_level() {
    let tree = BitTree::<64>::new(6);
    let low = 6 * DIRECT_BIT_PRICE;
    let high = 6 * (DIRECT_BIT_PRICE + 1);
    for symbol in [0, 1, 42, 63] {
        assert!((low..=high).contains(&tree.price(symbol)));
        assert!((low..=high).contains(&tree.reverse_price(symbol)));
    }
}

#[test]
fn tree_price_stays_near_one_bit_per_level_after_training() {
    let mut tree = BitTree::<8>::new(3);
    let mut encoder = Encoder::new();
    tree.encode(&mut encoder, 5);
    for symbol in [0, 4, 5, 7] {
        assert!((3 * DIRECT_BIT_PRICE..=3 * (DIRECT_BIT_PRICE + 1)).contains(&tree.price(symbol)));
    }
}

#[test]
fn flat_reverse_tree_round_trips() {
    let mut models = [BitModel::new(); 32];
    let mut encoder = Encoder::new();
    reverse_encode(&mut models, 5, 17, &mut encoder);
    let encoded = encoder.finish();

    let mut models = [BitModel::new(); 32];
    let mut decoder = Decoder::new(&encoded).unwrap();
    assert_eq!(reverse_decode(&mut models, 5, &mut decoder).unwrap(), 17);
}

#[test]
fn flat_reverse_tree_prices_a_fresh_symbol_near_one_bit_per_level() {
    let models = [BitModel::new(); 32];
    let price = reverse_price(&models, 5, 17);
    assert!((5 * DIRECT_BIT_PRICE..=5 * (DIRECT_BIT_PRICE + 1)).contains(&price));
}

#[test]
fn prices_are_bounded_by_the_table() {
    let mut model = BitModel::new();
    for prob_zero in [1, HALF / 2, HALF, PROB_TOTAL - HALF / 2, PROB_TOTAL - 1] {
        model.prob_zero = prob_zero;
        assert!(model.price(false) <= 16 * PROB_BITS);
        assert!(model.price(true) <= 16 * PROB_BITS);
    }
}
