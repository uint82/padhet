#![no_main]

use libfuzzer_sys::fuzz_target;
use padhet_core::format::Reader;

fuzz_target!(|data: &[u8]| {
    let Ok(mut reader) = Reader::new(data) else {
        return;
    };
    while let Ok(Some(_)) = reader.next_block() {}
});
