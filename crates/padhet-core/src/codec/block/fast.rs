//! Fast mode. A greedy parse with one lazy step, coded with the same token
//! model as balanced mode.

use crate::codec::greedy_parser;
use crate::codec::match_finder::MatchFinder;

use super::encode_tokens;

const WINDOW_SIZE: usize = 4 * 1024 * 1024;
const MATCH_FINDER_DEPTH: usize = 1;

pub(super) fn encode(data: &[u8]) -> Vec<u8> {
    let mut finder = MatchFinder::new(data, WINDOW_SIZE, MATCH_FINDER_DEPTH);
    let mut tokens = Vec::new();
    greedy_parser::parse(data, &mut finder, &mut tokens);
    encode_tokens(data, &tokens)
}
