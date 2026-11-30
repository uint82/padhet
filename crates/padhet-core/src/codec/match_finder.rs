//! LZ77 hash-chain match finder.
//!
//! Positions must be passed to [`MatchFinder::find`] or [`MatchFinder::skip`]
//! exactly once, in increasing order. The finder keeps a chain of earlier
//! positions with the same four byte hash and walks it closest first.

pub(crate) const MIN_MATCH_LEN: u32 = 4;
pub(crate) const MAX_MATCH_LEN: u32 = 273;
const HASH_BYTES: usize = MIN_MATCH_LEN as usize;
const WORD_BYTES: usize = 8;
const HASH_MULTIPLIER: u32 = 0x9E37_79B1;
const MIN_HASH_BITS: u32 = 10;
const MAX_HASH_BITS: u32 = 24;
const NIL: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Match {
    pub(crate) length: u32,
    pub(crate) distance: u32,
}

#[derive(Debug)]
pub(crate) struct MatchFinder<'a> {
    data: &'a [u8],
    window_size: usize,
    depth: usize,
    buffer_mask: usize,
    hash_bits: u32,
    head: Vec<u32>,
    prev: Vec<u32>,
    next_position: usize,
}

impl<'a> MatchFinder<'a> {
    pub(crate) fn new(data: &'a [u8], window_size: usize, depth: usize) -> Self {
        assert!(
            data.len() <= u32::MAX as usize,
            "match finder input exceeds 4 GiB"
        );
        // Round up so slot indexing is a mask instead of a division.
        let buffer_size = window_size.min(data.len()).max(1).next_power_of_two();
        let hash_bits = hash_bits_for(buffer_size);
        Self {
            data,
            window_size,
            depth: depth.max(1),
            buffer_mask: buffer_size - 1,
            hash_bits,
            head: vec![NIL; 1usize << hash_bits],
            prev: vec![NIL; buffer_size],
            next_position: 0,
        }
    }

    pub(crate) fn find(&mut self, position: usize, matches: &mut Vec<Match>) {
        debug_assert_eq!(position, self.next_position);
        matches.clear();
        if position + HASH_BYTES <= self.data.len() {
            let max_len = self.max_len(position);
            self.search(position, max_len, matches);
        }
        self.advance(position);
    }

    pub(crate) fn skip(&mut self, position: usize) {
        debug_assert_eq!(position, self.next_position);
        self.advance(position);
    }

    fn advance(&mut self, position: usize) {
        self.insert(position);
        self.next_position = position + 1;
    }

    fn search(&self, position: usize, max_len: u32, matches: &mut Vec<Match>) {
        let mut candidate = self.head[self.hash(position)];
        let mut best_len = MIN_MATCH_LEN - 1;
        for _ in 0..self.depth {
            if candidate == NIL {
                break;
            }
            let candidate_position = candidate as usize;
            let distance = position - candidate_position;
            if distance > self.window_size {
                break;
            }
            let length = self.match_len(candidate_position, position, max_len);
            if length > best_len {
                best_len = length;
                matches.push(Match {
                    length,
                    distance: distance as u32,
                });
                if length == max_len {
                    break;
                }
            }
            candidate = self.prev[candidate_position & self.buffer_mask];
        }
    }

    fn insert(&mut self, position: usize) {
        if position + HASH_BYTES > self.data.len() {
            return;
        }
        // A slot is reused after its position leaves the buffer. Searches
        // stop before following a chain link that old.
        let hash = self.hash(position);
        let slot = position & self.buffer_mask;
        self.prev[slot] = self.head[hash];
        self.head[hash] = position as u32;
    }

    fn max_len(&self, position: usize) -> u32 {
        max_match_len(self.data.len(), position)
    }

    fn hash(&self, position: usize) -> usize {
        hash_at(self.data, position, self.hash_bits)
    }

    fn match_len(&self, candidate: usize, position: usize, max_len: u32) -> u32 {
        match_length(self.data, candidate, position, max_len as usize)
    }
}

/// Length of the common prefix at `first` and `second`, up to `limit` bytes.
///
/// `first` must be the earlier position, so the limit also fits the later
/// slice. Comparing eight bytes at a time keeps long repeats cheap.
pub(crate) fn match_length(data: &[u8], first: usize, second: usize, limit: usize) -> u32 {
    match_length_from(data, first, second, 0, limit)
}

/// Common prefix length when the first `start` bytes are already known equal.
fn match_length_from(data: &[u8], first: usize, second: usize, start: usize, limit: usize) -> u32 {
    debug_assert!(first < second);
    let limit = limit.min(data.len() - second);
    let mut length = start.min(limit);
    while length + WORD_BYTES <= limit {
        let difference = read_word(data, first + length) ^ read_word(data, second + length);
        if difference != 0 {
            return (length + (difference.trailing_zeros() / 8) as usize) as u32;
        }
        length += WORD_BYTES;
    }
    while length < limit && data[first + length] == data[second + length] {
        length += 1;
    }
    length as u32
}

fn max_match_len(data_len: usize, position: usize) -> u32 {
    let remaining = data_len - position;
    remaining.min(MAX_MATCH_LEN as usize) as u32
}

fn hash_at(data: &[u8], position: usize, hash_bits: u32) -> usize {
    let bytes = &data[position..position + HASH_BYTES];
    let word = u32::from_le_bytes(bytes.try_into().expect("hash window is four bytes"));
    (word.wrapping_mul(HASH_MULTIPLIER) >> (u32::BITS - hash_bits)) as usize
}

fn hash_bits_for(buffer_size: usize) -> u32 {
    let bits = usize::BITS - buffer_size.leading_zeros();
    bits.clamp(MIN_HASH_BITS, MAX_HASH_BITS)
}

fn read_word(data: &[u8], position: usize) -> u64 {
    let bytes = &data[position..position + WORD_BYTES];
    u64::from_le_bytes(bytes.try_into().expect("word window is eight bytes"))
}

#[cfg(test)]
mod tests;
