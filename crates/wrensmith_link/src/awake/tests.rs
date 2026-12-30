// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::{Duration, Instant};

use super::{Awake, MOST, Patience};

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn a_night_of_sleep_counts_as_one_look() {
    let mut now = Instant::now();
    let mut clock = Awake::start(now);
    for _ in 0..3 {
        now += SECOND;
        clock.look(now);
    }
    now += 8 * 3600 * SECOND;
    assert_eq!(clock.look(now), 3 * SECOND + MOST);
    now += SECOND;
    assert_eq!(clock.look(now), 4 * SECOND + MOST);
}

#[test]
fn a_thread_that_looked_before_another_changes_nothing() {
    let now = Instant::now();
    let mut clock = Awake::start(now);
    let later = now + SECOND;
    assert_eq!(clock.look(later), SECOND);
    assert_eq!(clock.look(now), SECOND);
    assert_eq!(clock.look(later), SECOND);
}

#[test]
fn a_limit_without_time_is_over_at_once() {
    assert_eq!(Patience::new(Duration::ZERO).next_wait(), None);
}
