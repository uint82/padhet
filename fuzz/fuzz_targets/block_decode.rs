#![no_main]

use libfuzzer_sys::fuzz_target;
use padhet_core::codec::block::decode;
use padhet_fuzz::split_block;

fuzz_target!(|data: &[u8]| {
    let Some(block) = split_block(data) else {
        return;
    };
    if let Ok(decoded) = decode(block.encoded, block.raw_len, block.codec) {
        assert_eq!(decoded.len(), block.raw_len);
    }
});
