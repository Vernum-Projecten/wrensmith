// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::Cell;
use std::time::{Duration, Instant};

/// More files, folders and patterns than this are not looked at. A large game has some thousands.
const MOST: usize = 200_000;

/// How long one look takes at most. A project of a thousand packages needs less than a second.
pub(crate) const TIME: Duration = Duration::from_secs(10);

/// Limits the whole work of one look, however a project divides it.
pub(crate) struct Budget<'a> {
    time: Duration,
    until: Option<Instant>,
    left: Cell<usize>,
    state: Cell<State>,
    goes_on: &'a dyn Fn() -> bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum State {
    Enough,
    /// There was too much.
    Spent,
    /// The time was over.
    Late,
    Stopped,
}

impl<'a> Budget<'a> {
    pub(crate) fn new(time: Duration, goes_on: &'a dyn Fn() -> bool) -> Self {
        Self {
            time,
            // A time that no clock can hold is no limit.
            until: Instant::now().checked_add(time),
            left: Cell::new(MOST),
            state: Cell::new(State::Enough),
            goes_on,
        }
    }

    /// Returns how long the whole look may take.
    pub(crate) const fn time(&self) -> Duration {
        self.time
    }

    /// Takes one step, and says whether there was one left.
    pub(crate) fn step(&self) -> bool {
        if self.state.get() != State::Enough {
            return false;
        }
        let left = self.left.get().checked_sub(1);
        let state = if !(self.goes_on)() {
            State::Stopped
        } else if left.is_none() {
            State::Spent
        } else if self.until.is_some_and(|until| Instant::now() >= until) {
            State::Late
        } else {
            State::Enough
        };
        self.left.set(left.unwrap_or(0));
        self.state.set(state);
        state == State::Enough
    }

    /// Notes that something was left out for another reason.
    pub(crate) fn leave_out(&self) {
        if self.state.get() == State::Enough {
            self.state.set(State::Spent);
        }
    }

    pub(crate) fn is_spent(&self) -> bool {
        self.state.get() != State::Enough
    }

    /// Whether only more time was missing.
    pub(crate) fn is_late(&self) -> bool {
        self.state.get() == State::Late
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.state.get() == State::Stopped
    }
}
