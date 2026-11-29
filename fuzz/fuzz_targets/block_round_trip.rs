#![no_main]

use libfuzzer_sys::fuzz_target;
use padhet_core::codec::block::{decode, encode};
use padhet_fuzz::split_payload;

fuzz_target!(|data: &[u8]| {
    let Some((codec, raw)) = split_payload(data) else {
        return;
    };
    let encoded = encode(raw, codec);
    let decoded = decode(&encoded, raw.len(), codec).expect("encoded block must decode");
    assert!(decoded == raw, "block round trip mismatch");
});
