// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Says how long a start waits for the app to become the program.
///
/// One command can need several starts: the guard, the shell of the user and the program. When the file
/// of the app hangs, only the first one waits for the whole limit. The others soon after it get a tenth.
#[derive(Debug)]
pub(crate) struct Patience {
    limit: Duration,
    /// When a start ended without an answer, and none answered since then.
    silent: Mutex<Option<Instant>>,
}

impl Patience {
    pub(crate) const fn new(limit: Duration) -> Self {
        Self {
            limit,
            silent: Mutex::new(None),
        }
    }

    /// Returns how long a start waits that begins now.
    pub(crate) fn now(&self, now: Instant) -> Duration {
        let silent = *self.silent.lock().unwrap_or_else(PoisonError::into_inner);
        match silent {
            Some(silent) if now.saturating_duration_since(silent) < self.limit => self.limit / 10,
            _ => self.limit,
        }
    }

    /// Notes whether a start had an answer.
    pub(crate) fn ended(&self, had_answer: bool, now: Instant) {
        let mut silent = self.silent.lock().unwrap_or_else(PoisonError::into_inner);
        *silent = (!had_answer).then_some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_that_hangs_costs_the_limit_once() {
        let [limit, short] = [30, 3].map(Duration::from_secs);
        let patience = Patience::new(limit);
        let start = Instant::now();
        assert_eq!(patience.now(start), limit);
        patience.ended(false, start);
        assert_eq!(patience.now(start + short), short);
        // An answer or some time makes it patient again.
        assert_eq!(patience.now(start + limit), limit);
        patience.ended(true, start + short);
        assert_eq!(patience.now(start + short), limit);
    }
}
