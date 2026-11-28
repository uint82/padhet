use super::*;

fn find_at(data: &[u8], window_size: usize, depth: usize, position: usize) -> Vec<Match> {
    let mut finder = MatchFinder::new(data, window_size, depth);
    let mut matches = Vec::new();
    for skipped in 0..position {
        finder.skip(skipped);
    }
    finder.find(position, &mut matches);
    matches
}

fn matched(length: u32, distance: u32) -> Match {
    Match { length, distance }
}

#[test]
fn handles_empty_input() {
    let mut finder = MatchFinder::new(b"", 64, 4);
    let mut matches = Vec::new();
    finder.find(0, &mut matches);
    assert!(matches.is_empty());
}

#[test]
fn first_position_has_no_matches() {
    assert!(find_at(b"abcdabcd", 8, 4, 0).is_empty());
}

#[test]
fn finds_a_four_byte_repeat() {
    assert_eq!(find_at(b"abcdabcd", 8, 4, 4), vec![matched(4, 4)]);
}

#[test]
fn ignores_matches_shorter_than_four_bytes() {
    assert!(find_at(b"abcXabcY", 8, 4, 4).is_empty());
}

#[test]
fn finds_the_longest_match() {
    assert_eq!(find_at(b"abcdefabcdef", 12, 4, 6), vec![matched(6, 6)]);
}

#[test]
fn reports_matches_in_increasing_length_order() {
    assert_eq!(
        find_at(b"abcdeXabcdYabcde", 16, 4, 11),
        vec![matched(4, 5), matched(5, 11)]
    );
}

#[test]
fn keeps_only_the_closest_match_for_equal_lengths() {
    assert_eq!(find_at(b"abcdXabcdYabcdZ", 10, 4, 10), vec![matched(4, 5)]);
}

#[test]
fn depth_limits_how_far_the_chain_is_searched() {
    let data = b"abcdefghabcdXabcdefgh";
    assert_eq!(find_at(data, data.len(), 1, 13), vec![matched(4, 5)]);
    assert_eq!(
        find_at(data, data.len(), 2, 13),
        vec![matched(4, 5), matched(8, 13)]
    );
}

#[test]
fn rejects_matches_outside_the_window() {
    assert!(find_at(b"abcdXabcd", 4, 4, 5).is_empty());
    assert_eq!(find_at(b"abcdXabcd", 5, 4, 5), vec![matched(4, 5)]);
}

#[test]
fn zero_window_finds_nothing() {
    assert!(find_at(b"abcdabcd", 0, 4, 4).is_empty());
}

#[test]
fn window_larger_than_input_still_finds_matches() {
    assert_eq!(find_at(b"abcdabcd", 1024, 4, 4), vec![matched(4, 4)]);
}

#[test]
fn finds_overlapping_matches() {
    assert_eq!(find_at(&[b'a'; 16], 16, 4, 1), vec![matched(15, 1)]);
}

#[test]
fn clamps_match_length_to_the_maximum() {
    let data = vec![b'a'; MAX_MATCH_LEN as usize + 100];
    assert_eq!(
        find_at(&data, data.len(), 4, 1),
        vec![matched(MAX_MATCH_LEN, 1)]
    );
}

#[test]
fn stops_walking_outside_the_window() {
    assert_eq!(
        find_at(b"abcdabcdabcdabcdZ", 8, 100, 12),
        vec![matched(4, 4)]
    );
}

#[test]
fn handles_input_shorter_than_the_minimum_match() {
    let mut finder = MatchFinder::new(b"abc", 8, 4);
    let mut matches = Vec::new();
    for position in 0..=3 {
        finder.find(position, &mut matches);
        assert!(matches.is_empty());
    }
}

#[test]
fn find_clears_previous_matches() {
    let mut finder = MatchFinder::new(b"abcdabcdX", 8, 4);
    let mut matches = Vec::new();
    for position in 0..4 {
        finder.skip(position);
    }
    finder.find(4, &mut matches);
    assert_eq!(matches, vec![matched(4, 4)]);
    finder.find(5, &mut matches);
    assert!(matches.is_empty());
}

#[test]
fn zero_depth_searches_one_candidate() {
    assert_eq!(find_at(b"abcdabcd", 8, 0, 4), vec![matched(4, 4)]);
}

#[test]
fn match_len_can_return_less_than_the_minimum_match() {
    let finder = MatchFinder::new(b"abcXabcY", 8, 4);
    assert_eq!(finder.match_len(0, 4, 4), 3);
}

#[test]
fn match_len_stops_at_the_first_differing_byte() {
    let finder = MatchFinder::new(b"abcdefghabcdefgX", 16, 4);
    assert_eq!(finder.match_len(0, 8, 8), 7);
}

#[test]
fn match_len_crosses_word_boundaries() {
    let finder = MatchFinder::new(b"abcdefghijklmnopabcdefghijklmnoX", 32, 4);
    assert_eq!(finder.match_len(0, 16, 16), 15);
}
