// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Waking the engine in time for its next picture, on systems that wake a thread too late.

#[cfg(test)]
mod tests;

use std::fmt;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Until this long before it is due, the alarm waits as everybody does. It is more than two
/// steps of the clock of Windows, which are 15.6 ms.
const NEAR: Duration = Duration::from_millis(40);

/// The longest sleep near the time. Nothing ends a sleep, and another wait can be due before.
const SLICE: Duration = Duration::from_millis(4);

/// How long after its time a wait ends without the alarm.
const BACKUP: Duration = Duration::from_millis(100);

/// A wait this short is never much too long.
const SHORT: Duration = Duration::from_millis(1);

/// Wakes who waits for something or for a time, whichever comes first.
///
/// On Windows a wait with a time limit ends at a step of the clock, up to 15.6 ms too late. Only
/// a sleep of the standard library has a better clock there, and nothing can end it early. So
/// one thread sleeps, and wakes the one that waits. The thread stands still when nobody waits.
#[derive(Default)]
pub(crate) struct Alarm {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    /// The times to ring at, each with a number of its own.
    times: Vec<(u64, Instant)>,
    last: u64,
    /// Whether a thread rings.
    runs: bool,
    closed: bool,
}

/// A time to ring at, until this is dropped.
#[must_use = "dropping it stops the alarm"]
pub(crate) struct Set<'a> {
    alarm: &'a Alarm,
    number: u64,
}

impl Alarm {
    /// Whether this system needs the alarm.
    pub(crate) const NEEDED: bool = cfg!(windows);

    /// Makes an alarm for a thread that calls [`ring`](Self::ring).
    pub(crate) fn new(runs: bool) -> Self {
        let state = State {
            runs,
            ..State::default()
        };
        Self {
            state: Mutex::new(state),
            changed: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Rings at this time, when there is a thread for it.
    pub(crate) fn set(&self, time: Instant) -> Option<Set<'_>> {
        let mut state = self.lock();
        if !state.runs {
            return None;
        }
        state.last = state.last.wrapping_add(1);
        let number = state.last;
        state.times.push((number, time));
        drop(state);
        self.changed.notify_all();
        Some(Set {
            alarm: self,
            number,
        })
    }

    /// Calls `wake` at every time that was set, until the alarm closes.
    pub(crate) fn ring(&self, wake: impl Fn()) {
        let mut state = self.lock();
        while !state.closed {
            let Some(next) = state.times.iter().map(|(_, time)| *time).min() else {
                let changed = self.changed.wait(state);
                state = changed.unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            let now = Instant::now();
            let left = next.saturating_duration_since(now);
            if left > NEAR {
                let changed = self.changed.wait_timeout(state, left.saturating_sub(NEAR));
                state = changed.unwrap_or_else(PoisonError::into_inner).0;
                continue;
            }
            state.times.retain(|(_, time)| *time > now);
            drop(state);
            if left.is_zero() {
                wake();
            } else {
                thread::sleep(left.min(SLICE));
            }
            state = self.lock();
        }
    }

    /// Ends [`ring`](Self::ring).
    pub(crate) fn close(&self) {
        self.lock().closed = true;
        self.changed.notify_all();
    }
}

impl Drop for Set<'_> {
    fn drop(&mut self) {
        let number = self.number;
        self.alarm
            .lock()
            .times
            .retain(|(other, _)| *other != number);
    }
}

impl fmt::Debug for Alarm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Alarm").finish_non_exhaustive()
    }
}

/// Returns how long a thread may wait at once when this much time is left.
pub(crate) fn wait_at_once(left: Duration, alarm: Option<&Set<'_>>) -> Duration {
    if alarm.is_some() {
        left.saturating_add(BACKUP)
    } else if cfg!(target_os = "macos") {
        part(left)
    } else {
        left
    }
}

/// Returns a part of a wait.
///
/// macOS wakes a thread too late to save energy, and the later the longer it waits: half of the
/// time on a Mac, and twice the time on a slow virtual one. Parts that become shorter end when
/// they should there.
fn part(left: Duration) -> Duration {
    if left > SHORT {
        left.mul_f32(0.3)
    } else {
        left
    }
}
