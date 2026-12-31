// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A queue between threads with a limit, for code that waits and for code that must not.

#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use crate::alarm::{Alarm, wait_at_once};
use crate::awake::Patience;

pub(crate) struct Queue<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
    limit: usize,
}

struct State<T> {
    items: VecDeque<T>,
    closed: bool,
    waiting: Vec<Waker>,
}

/// What is next in a queue.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Next<T> {
    Item(T),
    /// Nothing yet, or not in time.
    Nothing,
    /// Nothing, and nothing will come.
    Closed,
}

/// An item had no place, because the queue is full or closed.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct NoPlace;

impl<T> Queue<T> {
    pub(crate) fn new(limit: usize) -> Self {
        let state = State {
            items: VecDeque::new(),
            closed: false,
            waiting: Vec::new(),
        };
        Self {
            state: Mutex::new(state),
            changed: Condvar::new(),
            limit,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wakes everyone who waits. A waker can run code of others, so the lock is gone by then.
    fn tell(&self, mut state: MutexGuard<'_, State<T>>) {
        let waiting = std::mem::take(&mut state.waiting);
        drop(state);
        self.changed.notify_all();
        for waker in waiting {
            waker.wake();
        }
    }

    /// Adds an item when there is a place.
    pub(crate) fn put(&self, item: T) -> Result<(), NoPlace> {
        let mut state = self.lock();
        if state.closed || state.items.len() >= self.limit {
            return Err(NoPlace);
        }
        state.items.push_back(item);
        self.tell(state);
        Ok(())
    }

    /// Adds an item without looking at the limit, unless the queue is closed. Returns whether the
    /// queue took it.
    ///
    /// Only for items whose number has a limit of its own, such as answers to questions.
    pub(crate) fn put_always(&self, item: T) -> bool {
        let mut state = self.lock();
        if state.closed {
            return false;
        }
        state.items.push_back(item);
        self.tell(state);
        true
    }

    /// Adds an item, and waits for a place. Returns whether the queue took it.
    pub(crate) fn put_waiting(&self, item: T) -> bool {
        let state = self.lock();
        let mut state = self
            .changed
            .wait_while(state, |state| {
                !state.closed && state.items.len() >= self.limit
            })
            .unwrap_or_else(PoisonError::into_inner);
        if state.closed {
            return false;
        }
        state.items.push_back(item);
        self.tell(state);
        true
    }

    /// Makes this the only item, and returns the newest of the ones it replaces.
    pub(crate) fn put_newest(&self, item: T) -> Option<T> {
        let mut state = self.lock();
        if state.closed {
            return Some(item);
        }
        let old = state.items.pop_back();
        state.items.clear();
        state.items.push_back(item);
        self.tell(state);
        old
    }

    /// Changes the items in place, unless the queue is closed.
    pub(crate) fn change(&self, change: impl FnOnce(&mut VecDeque<T>)) {
        let mut state = self.lock();
        if !state.closed {
            change(&mut state.items);
            self.tell(state);
        }
    }

    /// Takes the next item without waiting.
    pub(crate) fn take(&self) -> Next<T> {
        self.take_from(self.lock())
    }

    fn take_from(&self, mut state: MutexGuard<'_, State<T>>) -> Next<T> {
        match state.items.pop_front() {
            Some(item) => {
                drop(state);
                // Someone may wait for a place.
                self.changed.notify_all();
                Next::Item(item)
            }
            None if state.closed => Next::Closed,
            None => Next::Nothing,
        }
    }

    /// Takes the next item, and waits for it. Returns nothing when the queue is closed.
    pub(crate) fn take_waiting(&self) -> Option<T> {
        let state = self.lock();
        let state = self
            .changed
            .wait_while(state, |state| !state.closed && state.items.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        match self.take_from(state) {
            Next::Item(item) => Some(item),
            Next::Nothing | Next::Closed => None,
        }
    }

    /// Takes the next item, and waits at most this long for it.
    pub(crate) fn take_within(&self, limit: Duration) -> Next<T> {
        self.take_patiently(&mut Patience::new(limit))
    }

    /// Takes the next item, and waits for it as long as there is patience.
    pub(crate) fn take_patiently(&self, patience: &mut Patience) -> Next<T> {
        let mut state = self.lock();
        while !state.closed && state.items.is_empty() {
            let Some(wait) = patience.next_wait() else {
                break;
            };
            state = self
                .changed
                .wait_timeout(state, wait)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        self.take_from(state)
    }

    /// Takes the next item, and waits for it until this time. The end of the wait is as exact as
    /// the system allows. Nothing wakes the thread in between but an item or the end.
    ///
    /// Unlike the other limits this one goes on while the computer sleeps, where that is so.
    pub(crate) fn take_until(&self, due: Option<Instant>, alarm: &Alarm) -> Next<T> {
        let mut set = None;
        let mut state = self.lock();
        while !state.closed && state.items.is_empty() {
            let Some(due) = due else {
                // No clock can hold the time, so there is none.
                let changed = self.changed.wait(state);
                state = changed.unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            if set.is_none() {
                set = alarm.set(due);
            }
            state = self
                .changed
                .wait_timeout(state, wait_at_once(left, set.as_ref()))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        self.take_from(state)
    }

    /// Lets everyone who waits look at the clock.
    pub(crate) fn wake(&self) {
        // Whoever looked before the lock waits by now, and hears this.
        drop(self.lock());
        self.changed.notify_all();
    }

    /// Takes the next item, or wakes the task when there is one.
    pub(crate) fn poll_take(&self, context: &Context<'_>) -> Poll<Option<T>> {
        let mut state = self.lock();
        if state.items.is_empty() && !state.closed {
            let waker = context.waker();
            if !state.waiting.iter().any(|other| other.will_wake(waker)) {
                state.waiting.push(waker.clone());
            }
            return Poll::Pending;
        }
        match self.take_from(state) {
            Next::Item(item) => Poll::Ready(Some(item)),
            Next::Nothing | Next::Closed => Poll::Ready(None),
        }
    }

    /// Lets nothing in any more. What is in the queue can still be taken.
    pub(crate) fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        self.tell(state);
    }
}

impl<T> fmt::Debug for Queue<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Queue").finish_non_exhaustive()
    }
}
