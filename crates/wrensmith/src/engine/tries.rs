// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How often the engine starts again by itself, and how long each pause is.

use std::time::Duration;

/// The pause before each new start. After the last one, only a person starts it again.
///
/// A graphics card that is gone comes back within some seconds, for example after an update of
/// its driver. The pauses together give it that time.
const PAUSES: [Duration; 4] = [
    Duration::ZERO,
    Duration::from_secs(1),
    Duration::from_secs(4),
    Duration::from_secs(15),
];

/// An engine that worked for so long did not fail because of its start.
const STEADY: Duration = Duration::from_secs(60);

/// Counts the starts that came to nothing.
#[derive(Debug, Default)]
pub(super) struct Tries(usize);

impl Tries {
    /// Returns the pause before the next start, or nothing when it failed too often.
    pub(super) fn next(&mut self) -> Option<Duration> {
        let pause = PAUSES.get(self.0).copied();
        self.0 = self.0.saturating_add(1);
        pause
    }

    /// Whether an engine that worked for so long did not fail because of its start.
    pub(super) fn is_steady(time: Duration) -> bool {
        time >= STEADY
    }

    /// Notes that an engine worked until now.
    pub(super) fn worked_for(&mut self, time: Duration) {
        if Self::is_steady(time) {
            self.0 = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{PAUSES, STEADY, Tries};

    #[test]
    fn the_pauses_grow_and_come_to_an_end() {
        let mut tries = Tries::default();
        let mut before = None;
        for _ in PAUSES {
            // An engine that ends right after its start changes nothing.
            tries.worked_for(Duration::from_secs(5));
            let pause = tries.next().unwrap();
            assert!(before.is_none_or(|before| before < pause));
            before = Some(pause);
        }
        assert_eq!(tries.next(), None);
        tries.worked_for(STEADY);
        assert_eq!(tries.next(), Some(Duration::ZERO));
    }
}
