// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::Cell;
use std::time::{Duration, Instant};

/// More files, folders and patterns than this are not looked at. A large game has some thousands.
const MOST: usize = 200_000;

/// Limits the whole work of one look, however a project divides it.
pub(super) struct Budget<'a> {
    until: Option<Instant>,
    left: Cell<usize>,
    state: Cell<State>,
    goes_on: &'a dyn Fn() -> bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum State {
    Enough,
    Spent,
    Stopped,
}

impl<'a> Budget<'a> {
    pub(super) fn new(time: Duration, goes_on: &'a dyn Fn() -> bool) -> Self {
        Self {
            // A time that no clock can hold is no limit.
            until: Instant::now().checked_add(time),
            left: Cell::new(MOST),
            state: Cell::new(State::Enough),
            goes_on,
        }
    }

    /// Takes one step, and says whether there was one left.
    pub(super) fn step(&self) -> bool {
        if self.state.get() != State::Enough {
            return false;
        }
        let left = self.left.get().checked_sub(1);
        let state = if !(self.goes_on)() {
            State::Stopped
        } else if left.is_none() || self.until.is_some_and(|until| Instant::now() >= until) {
            State::Spent
        } else {
            State::Enough
        };
        self.left.set(left.unwrap_or(0));
        self.state.set(state);
        state == State::Enough
    }

    /// Notes that something was left out for another reason.
    pub(super) fn leave_out(&self) {
        if self.state.get() == State::Enough {
            self.state.set(State::Spent);
        }
    }

    pub(super) fn is_spent(&self) -> bool {
        self.state.get() != State::Enough
    }

    pub(super) fn is_stopped(&self) -> bool {
        self.state.get() == State::Stopped
    }
}
