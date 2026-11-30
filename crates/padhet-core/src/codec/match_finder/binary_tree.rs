//! LZ77 binary-tree match finder.
//!
//! The tree is keyed by the bytes after each position, so every step down
//! compares candidates that are already known to share a prefix. Long
//! repeats are found in a handful of steps instead of walking a hash chain.

use super::{
    HASH_BYTES, MIN_MATCH_LEN, Match, NIL, hash_at, hash_bits_for, match_length_from, max_match_len,
};

pub(crate) struct BinaryTreeFinder<'a> {
    data: &'a [u8],
    window_size: usize,
    depth: usize,
    buffer_mask: usize,
    hash_bits: u32,
    head: Vec<u32>,
    son: Vec<u32>,
    next_position: usize,
}

impl<'a> BinaryTreeFinder<'a> {
    pub(crate) fn new(data: &'a [u8], window_size: usize, depth: usize) -> Self {
        assert!(
            data.len() <= u32::MAX as usize,
            "match finder input exceeds 4 GiB"
        );
        let buffer_size = window_size.min(data.len()).max(1).next_power_of_two();
        let hash_bits = hash_bits_for(buffer_size);
        Self {
            data,
            window_size,
            depth: depth.max(1),
            buffer_mask: buffer_size - 1,
            hash_bits,
            head: vec![NIL; 1usize << hash_bits],
            son: vec![NIL; buffer_size * 2],
            next_position: 0,
        }
    }

    pub(crate) fn find(&mut self, position: usize, matches: &mut Vec<Match>) {
        debug_assert_eq!(position, self.next_position);
        matches.clear();
        if position + HASH_BYTES <= self.data.len() {
            let max_len = max_match_len(self.data.len(), position);
            self.search(position, max_len, matches);
        }
        self.next_position = position + 1;
    }

    fn search(&mut self, position: usize, max_len: u32, matches: &mut Vec<Match>) {
        let hash = hash_at(self.data, position, self.hash_bits);
        let candidate = self.head[hash];
        self.head[hash] = position as u32;
        let walk = Walk::new(position & self.buffer_mask);
        Search {
            finder: self,
            position,
            max_len,
            matches,
            walk,
        }
        .run(candidate);
    }
}

struct Search<'f, 'a> {
    finder: &'f mut BinaryTreeFinder<'a>,
    position: usize,
    max_len: u32,
    matches: &'f mut Vec<Match>,
    walk: Walk,
}

impl Search<'_, '_> {
    fn run(&mut self, mut candidate: u32) {
        for _ in 0..self.finder.depth {
            if self.walk.finished {
                break;
            }
            let Some(next) = self.step(candidate) else {
                break;
            };
            candidate = next;
        }
        if !self.walk.finished {
            self.finder.son[self.walk.less] = NIL;
            self.finder.son[self.walk.greater] = NIL;
        }
    }

    fn step(&mut self, candidate: u32) -> Option<u32> {
        if candidate == NIL {
            return None;
        }
        let candidate_position = candidate as usize;
        let distance = self.position - candidate_position;
        if distance == 0 || distance > self.finder.window_size || distance > self.finder.buffer_mask
        {
            return None;
        }
        let length = self.common_length(candidate_position);
        if length > self.walk.best_len {
            self.walk.best_len = length;
            self.matches.push(Match {
                length,
                distance: distance as u32,
            });
            if length == self.max_len {
                self.finish(candidate_position);
                return None;
            }
        }
        self.descend(candidate, length)
    }

    fn common_length(&self, candidate_position: usize) -> u32 {
        let length = self.walk.greater_len.min(self.walk.less_len);
        if length < self.max_len
            && self.finder.data[candidate_position + length as usize]
                == self.finder.data[self.position + length as usize]
        {
            match_length_from(
                self.finder.data,
                candidate_position,
                self.position,
                length as usize + 1,
                self.max_len as usize,
            )
        } else {
            length
        }
    }

    fn descend(&mut self, candidate: u32, length: u32) -> Option<u32> {
        let pair = (candidate as usize & self.finder.buffer_mask) << 1;
        let is_less = self.finder.data[candidate as usize + length as usize]
            < self.finder.data[self.position + length as usize];
        if is_less {
            self.finder.son[self.walk.less] = candidate;
            self.walk.less = pair + 1;
            self.walk.less_len = length;
            Some(self.finder.son[self.walk.less])
        } else {
            self.finder.son[self.walk.greater] = candidate;
            self.walk.greater = pair;
            self.walk.greater_len = length;
            Some(self.finder.son[self.walk.greater])
        }
    }

    fn finish(&mut self, candidate_position: usize) {
        let pair = (candidate_position & self.finder.buffer_mask) << 1;
        self.walk.finished = true;
        self.finder.son[self.walk.less] = self.finder.son[pair];
        self.finder.son[self.walk.greater] = self.finder.son[pair + 1];
    }
}

struct Walk {
    less: usize,
    greater: usize,
    less_len: u32,
    greater_len: u32,
    best_len: u32,
    finished: bool,
}

impl Walk {
    fn new(slot: usize) -> Self {
        Self {
            less: slot << 1,
            greater: (slot << 1) + 1,
            less_len: 0,
            greater_len: 0,
            best_len: MIN_MATCH_LEN - 1,
            finished: false,
        }
    }
}

#[cfg(test)]
mod tests;
