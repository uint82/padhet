//! LZMA state machine shared by the token model and the optimal parser.
//!
//! The state remembers whether the last token was a literal or a match and how
//! many matches came before it. Recent distances live here too, because coding
//! a match as a rep changes both the price and the next state.

pub(crate) const STATES: usize = 12;
pub(crate) const REPS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CoderState {
    pub(crate) state: usize,
    pub(crate) reps: [u32; REPS],
}

impl CoderState {
    pub(crate) const fn new() -> Self {
        Self {
            state: 0,
            reps: [1; REPS],
        }
    }

    pub(crate) fn find_rep(self, distance: u32) -> Option<usize> {
        self.reps.iter().position(|&rep| rep == distance)
    }

    pub(crate) fn after_literal(self) -> Self {
        let state = if self.state < 4 {
            0
        } else if self.state < 10 {
            self.state - 3
        } else {
            self.state - 6
        };
        Self { state, ..self }
    }

    pub(crate) fn after_match(self, distance: u32) -> Self {
        let mut reps = self.reps;
        reps.rotate_right(1);
        reps[0] = distance;
        Self {
            state: if self.state < 7 { 7 } else { 10 },
            reps,
        }
    }

    pub(crate) fn after_rep(self, rep: usize) -> Self {
        let mut reps = self.reps;
        let distance = reps[rep];
        reps[..=rep].rotate_right(1);
        reps[0] = distance;
        Self {
            state: if self.state < 7 { 8 } else { 11 },
            reps,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_state_zero_and_unit_distances() {
        assert_eq!(CoderState::new().state, 0);
        assert_eq!(CoderState::new().reps, [1; REPS]);
    }

    #[test]
    fn a_literal_moves_through_the_literal_states() {
        let state = CoderState {
            state: 11,
            ..CoderState::new()
        };
        assert_eq!(state.after_literal().state, 5);
    }

    #[test]
    fn a_match_moves_to_a_match_state() {
        assert_eq!(CoderState::new().after_match(7).state, 7);
    }

    #[test]
    fn a_rep_moves_to_a_rep_state() {
        assert_eq!(CoderState::new().after_rep(0).state, 8);
        assert_eq!(CoderState::new().after_match(7).after_rep(0).state, 11);
    }

    #[test]
    fn a_match_pushes_its_distance_in_front() {
        let state = CoderState::new()
            .after_match(10)
            .after_match(20)
            .after_match(30)
            .after_match(40)
            .after_match(50);
        assert_eq!(state.reps, [50, 40, 30, 20]);
    }

    #[test]
    fn a_rep_promotes_its_distance_without_dropping_others() {
        let state = CoderState::new()
            .after_match(10)
            .after_match(20)
            .after_match(30)
            .after_match(40)
            .after_rep(2);
        assert_eq!(state.reps, [20, 40, 30, 10]);
    }

    #[test]
    fn finds_a_recent_distance() {
        let state = CoderState::new().after_match(7);
        assert_eq!(state.find_rep(7), Some(0));
        assert_eq!(state.find_rep(8), None);
    }
}
