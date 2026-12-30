// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Time that only passes while the computer is awake.
//!
//! On Windows an [`Instant`] goes on during sleep, and on macOS and Linux it does not. Who waits
//! looks at the clock often, so a long time between two looks means that nothing ran at all.

#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

/// How long a wait may be before it looks at the clock again.
pub(crate) const LOOK: Duration = Duration::from_secs(1);

/// The most that counts between two looks. A busy computer can be late.
const MOST: Duration = Duration::from_secs(2);

/// A wait this short is never much too long.
const SHORT: Duration = Duration::from_millis(1);

/// A clock that leaves out sleep, as long as somebody looks at it once in every [`LOOK`].
#[derive(Debug)]
pub(crate) struct Awake {
    last: Instant,
    time: Duration,
}

impl Awake {
    pub(crate) const fn start(at: Instant) -> Self {
        Self {
            last: at,
            time: Duration::ZERO,
        }
    }

    /// Returns the time since the start.
    pub(crate) fn look(&mut self, at: Instant) -> Duration {
        let passed = at.saturating_duration_since(self.last).min(MOST);
        self.last = self.last.max(at);
        self.time = self.time.saturating_add(passed);
        self.time
    }
}

/// A time limit that leaves out sleep, and ends when it should.
///
/// macOS wakes a thread up to half of its waiting time too late, to save energy. A wait for the
/// next picture would make every picture late, so this waits in parts that become shorter.
#[derive(Debug)]
pub(crate) struct Patience {
    clock: Awake,
    limit: Duration,
}

impl Patience {
    pub(crate) fn new(limit: Duration) -> Self {
        Self::start(limit, Instant::now())
    }

    const fn start(limit: Duration, at: Instant) -> Self {
        let clock = Awake::start(at);
        Self { clock, limit }
    }

    /// Returns how long to wait before the next call, or nothing when the time is over.
    pub(crate) fn next_wait(&mut self) -> Option<Duration> {
        self.wait_at(Instant::now())
    }

    fn wait_at(&mut self, at: Instant) -> Option<Duration> {
        let left = self.limit.saturating_sub(self.clock.look(at)).min(LOOK);
        if left > SHORT {
            Some(left.mul_f32(0.6))
        } else {
            (!left.is_zero()).then_some(left)
        }
    }
}
