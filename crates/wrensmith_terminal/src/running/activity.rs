// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::{Duration, Instant};

/// How long a program writes before it counts as busy. A prompt or an answer to a key is shorter.
const BUSY_AFTER: Duration = Duration::from_millis(300);
/// How long nothing comes before a program counts as quiet.
const QUIET_AFTER: Duration = Duration::from_secs(1);
/// What comes so soon after a key is the answer to it.
const ANSWER: Duration = Duration::from_millis(150);

/// Finds out whether a program is busy, from the times at which it writes. It never looks at what.
#[derive(Debug, Default)]
pub(super) struct Activity {
    began: Option<Instant>,
    last: Option<Instant>,
    typed: Option<Instant>,
    is_busy: bool,
}

impl Activity {
    /// Hears that the person did something.
    pub(super) fn typed(&mut self, now: Instant) {
        self.typed = Some(now);
    }

    /// Hears that the program wrote something, and says whether it became busy.
    pub(super) fn wrote(&mut self, now: Instant) -> bool {
        let is_answer = self
            .typed
            .is_some_and(|typed| now.duration_since(typed) < ANSWER);
        if is_answer && !self.is_busy {
            return false;
        }
        self.last = Some(now);
        let began = *self.began.get_or_insert(now);
        let becomes_busy = !self.is_busy && now.duration_since(began) >= BUSY_AFTER;
        self.is_busy |= becomes_busy;
        becomes_busy
    }

    /// Returns when to look again. A program at rest needs no look.
    pub(super) fn looks_at(&self) -> Option<Instant> {
        self.last?.checked_add(QUIET_AFTER)
    }

    /// Says whether a busy program became quiet.
    pub(super) fn looks(&mut self, now: Instant) -> bool {
        if self.looks_at().is_none_or(|at| at > now) {
            return false;
        }
        let was_busy = self.is_busy;
        *self = Self::default();
        was_busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_busy_while_it_goes_on_writing() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut activity = Activity::default();
        assert_eq!(activity.looks_at(), None);
        assert!(!activity.wrote(at(0)));
        assert!(!activity.wrote(at(200)));
        assert!(activity.wrote(at(400)));
        assert!(!activity.wrote(at(600)));
        assert!(!activity.looks(at(1_500)));
        assert!(activity.looks(at(1_600)));
        assert_eq!(activity.looks_at(), None);
        assert!(!activity.looks(at(9_000)));
    }

    #[test]
    fn a_prompt_and_the_answer_to_a_key_are_no_work() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut activity = Activity::default();
        assert!(!activity.wrote(at(0)));
        assert!(!activity.looks(at(1_100)));
        for key in 0..50 {
            activity.typed(at(2_000 + key * 100));
            assert!(!activity.wrote(at(2_010 + key * 100)));
        }
    }
}
