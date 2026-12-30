// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::{Duration, Instant};

/// The shortest time between two rounds, for a pointer that tells its place very often.
const FASTEST: Duration = Duration::from_nanos(8_333_333);

/// The time between two rounds while something moves.
const MOVING: Duration = Duration::from_nanos(16_666_667);

/// The longest time between two rounds. A round finds what came without a message, such as a
/// model from the disk. After something happened the time doubles from round to round up to this,
/// so a model waits about as long as it took to read, and a still view costs next to nothing.
const RESTING: Duration = Duration::from_secs(1);

/// Knows when the next round is due.
#[derive(Debug)]
pub(super) struct Clock {
    began: Instant,
    /// The time from the last round to the next.
    step: Duration,
    /// When the next round is due if no message comes.
    due: Instant,
}

impl Clock {
    pub(super) const fn new(now: Instant) -> Self {
        Self {
            began: now,
            step: MOVING,
            due: now,
        }
    }

    pub(super) const fn begins(&mut self, now: Instant) {
        self.began = now;
    }

    /// Plans the next round from the plan of the last one, so that waking up a little late does
    /// not add up. After a longer delay it starts anew.
    ///
    /// A round that came from a message leaves room for the next message. Without that, a pointer
    /// that moves sixty times a second would ask for two pictures each time.
    pub(super) fn ends(&mut self, busy: bool, heard: bool) {
        if heard {
            self.step = MOVING;
            self.due = self.began + MOVING * 2;
            return;
        }
        self.step = if busy {
            MOVING
        } else {
            (self.step * 2).min(RESTING)
        };
        let earliest = self.began.checked_sub(MOVING / 2).unwrap_or(self.began);
        let planned = self.due.max(earliest);
        self.due = planned.min(self.began) + self.step;
    }

    /// Returns how long to wait for a message. After one came, only what is left of the
    /// shortest time.
    pub(super) fn rest(&self, now: Instant, heard: bool) -> Duration {
        let until = if heard {
            self.began + FASTEST
        } else {
            self.due
        };
        until.saturating_duration_since(now)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{Clock, FASTEST, MOVING, RESTING};

    #[test]
    fn late_rounds_do_not_make_the_movement_slower() {
        let start = Instant::now();
        let mut clock = Clock::new(start);
        let late = MOVING / 8;
        for round in 0..60 {
            let now = start + MOVING * round + late;
            clock.begins(now);
            clock.ends(true, false);
            let next = start + MOVING * (round + 1);
            let rest = clock.rest(now + late, false);
            assert_eq!(now + late + rest, next, "round {round}");
        }
    }

    #[test]
    fn a_round_that_takes_too_long_is_not_caught_up() {
        let start = Instant::now();
        let mut clock = Clock::new(start);
        clock.begins(start);
        let late = start + MOVING * 10;
        clock.ends(true, false);
        clock.begins(late);
        clock.ends(true, false);
        let rest = clock.rest(late, false);
        assert!(rest >= MOVING / 2, "a new round comes after {rest:?}");
    }

    #[test]
    fn it_rests_when_nothing_happened_for_a_while() {
        let start = Instant::now();
        let mut clock = Clock::new(start);
        clock.begins(start);
        clock.ends(true, false);
        assert_eq!(clock.rest(start, false), MOVING);
        let mut now = start;
        let mut rounds = 0;
        while clock.rest(now, false) < RESTING {
            now += clock.rest(now, false);
            clock.begins(now);
            clock.ends(false, false);
            rounds += 1;
        }
        assert!(rounds < 8, "{rounds} rounds until it rests");
        assert_eq!(clock.rest(now, false), RESTING);
        clock.begins(now);
        clock.ends(true, false);
        assert!(clock.rest(now, false) <= MOVING, "something moves again");
    }

    #[test]
    fn a_message_is_worked_on_at_once_but_not_too_often() {
        let start = Instant::now();
        let mut clock = Clock::new(start);
        clock.begins(start);
        clock.ends(false, false);
        assert_eq!(clock.rest(start + RESTING, true), std::time::Duration::ZERO);
        assert_eq!(clock.rest(start, true), FASTEST);
    }

    #[test]
    fn inputs_set_the_pace_while_they_come() {
        let start = Instant::now();
        let mut clock = Clock::new(start);
        for round in 0..10 {
            let now = start + MOVING * round;
            clock.begins(now);
            clock.ends(true, true);
            assert!(
                clock.rest(now, false) > MOVING,
                "the next input comes first"
            );
        }
    }
}
