#![no_main]

use std::io::Cursor;

use libfuzzer_sys::fuzz_target;
use padhet_core::format::RandomAccessReader;

const MAX_ENTRY_SIZE: u64 = 64 * 1024;
const MAX_ENTRIES_READ: usize = 64;

fuzz_target!(|data: &[u8]| {
    let Ok(mut reader) = RandomAccessReader::new(Cursor::new(data)) else {
        return;
    };
    let count = reader.entries().len().min(MAX_ENTRIES_READ);
    for index in 0..count {
        if reader.entries()[index].size <= MAX_ENTRY_SIZE {
            let _ = reader.read_entry(index);
        }
    }
});
