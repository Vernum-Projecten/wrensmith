// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Brings the newest value somewhere in a thread of its own.
///
/// A place that does not answer, such as a pipe that nobody reads or a disk on the network,
/// only stops this thread. A newer value takes the place of one that still waits.
#[derive(Debug)]
pub(super) struct Courier<T> {
    shared: Arc<Shared<T>>,
}

#[derive(Debug)]
struct Shared<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

#[derive(Debug)]
struct State<T> {
    waiting: Option<T>,
    given: u64,
    /// The numbers of the values that were sent and have not arrived.
    underway: VecDeque<u64>,
    arrived: u64,
    /// When the oldest value was given that has not arrived, or was overtaken.
    since: Option<Instant>,
    /// Someone waited in vain. Nobody waits again until it goes on.
    stuck: bool,
    broken: bool,
    closed: bool,
}

impl<T: Send + 'static> Courier<T> {
    /// Starts the thread. It ends after the first error.
    pub(super) fn new(
        name: &str,
        mut carry: impl FnMut(T) -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared::new());
        let theirs = Arc::clone(&shared);
        thread::Builder::new().name(name.into()).spawn(move || {
            while let Some(value) = theirs.next() {
                if !theirs.heard(carry(value)) {
                    return;
                }
            }
        })?;
        Ok(Self { shared })
    }

    /// The same for a place that says when it has a value. `answer` waits for that.
    ///
    /// A newer value does not wait for the answer to an older one, so the place finds the
    /// newest value when it listens again, also when this process is gone by then.
    ///
    /// After a wrong answer the values still go out, and `carry` is kept until the courier is dropped.
    /// The guard takes the end of its pipe for the end of the app, and then it ends every program.
    pub(super) fn with_answers(
        name: &str,
        mut carry: impl FnMut(T) -> io::Result<()> + Send + 'static,
        mut answer: impl FnMut() -> io::Result<()> + Send + 'static,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared::new());
        let theirs = Arc::clone(&shared);
        thread::Builder::new()
            .name(format!("{name} answers"))
            .spawn(move || while theirs.heard(answer()) {})?;
        let theirs = Arc::clone(&shared);
        let carrying = thread::Builder::new().name(name.into()).spawn(move || {
            while let Some(value) = theirs.next() {
                if let Err(error) = carry(value) {
                    theirs.heard(Err(error));
                    return;
                }
            }
        });
        carrying.map(|_thread| Self { shared })
    }

    pub(super) fn give(&self, value: T) {
        let mut state = self.shared.lock();
        state.waiting = Some(value);
        state.given = state.given.saturating_add(1);
        state.since.get_or_insert_with(Instant::now);
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Waits until everything that was given has arrived, and says whether it did.
    ///
    /// After one wait in vain this does not wait again, so a place that hangs costs `limit`
    /// once.
    pub(super) fn wait(&self, limit: Duration) -> bool {
        let state = self.shared.lock();
        let wanted = state.given;
        let mut state = self
            .shared
            .changed
            .wait_timeout_while(state, limit, |state| {
                state.arrived < wanted && !state.broken && !state.stuck
            })
            .unwrap_or_else(PoisonError::into_inner)
            .0;
        let arrived = state.arrived >= wanted;
        state.stuck = !arrived;
        arrived
    }

    /// Says whether values still arrive, each within `limit`. It never waits.
    pub(super) fn works(&self, limit: Duration) -> bool {
        let state = self.shared.lock();
        let late = state.since.is_some_and(|since| since.elapsed() > limit);
        !late && !state.stuck && !state.broken
    }
}

impl<T> Shared<T> {
    fn new() -> Self {
        Self {
            state: Mutex::new(State {
                waiting: None,
                given: 0,
                underway: VecDeque::new(),
                arrived: 0,
                since: None,
                stuck: false,
                broken: false,
                closed: false,
            }),
            changed: Condvar::new(),
        }
    }

    /// Notes what became of the oldest value on its way, and says whether to go on.
    fn heard(&self, result: io::Result<()>) -> bool {
        let mut state = self.lock();
        match result {
            Ok(()) => {
                // An answer without a value says nothing.
                if let Some(number) = state.underway.pop_front() {
                    state.arrived = number;
                    state.stuck = false;
                    state.since = (state.given > number).then(Instant::now);
                }
            }
            Err(error) => {
                if !state.closed {
                    tracing::warn!(%error, "the list of programs did not arrive");
                }
                state.broken = true;
            }
        }
        let goes_on = !state.broken;
        drop(state);
        self.changed.notify_all();
        goes_on
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for a value. The last one is still brought after the courier was closed.
    fn next(&self) -> Option<T> {
        let mut state = self
            .changed
            .wait_while(self.lock(), |state| {
                state.waiting.is_none() && !state.closed
            })
            .unwrap_or_else(PoisonError::into_inner);
        let number = state.given;
        let value = state.waiting.take()?;
        // An answer can come before the value is sent in full. Nobody hears one after an error.
        if !state.broken {
            state.underway.push_back(number);
        }
        Some(value)
    }
}

impl<T> Drop for Courier<T> {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn the_last_value_arrives_also_after_the_end() {
        let (tell, told) = mpsc::channel();
        let courier = Courier::new("test", move |value| {
            tell.send(value).map_err(io::Error::other)
        })
        .expect("a thread");
        courier.give(1);
        assert!(courier.wait(LONG) && courier.works(LONG));
        courier.give(2);
        drop(courier);
        assert_eq!(told.iter().collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn a_place_that_hangs_costs_the_limit_once_and_can_go_on() {
        let (go_on, gate) = mpsc::channel::<()>();
        let courier = Courier::new("test", move |_: u8| gate.recv().map_err(io::Error::other))
            .expect("a thread");
        courier.give(1);
        assert!(!courier.wait(Duration::from_millis(20)));
        assert!(!courier.works(LONG));
        // This would take a minute if it waited again.
        let begun = std::time::Instant::now();
        courier.give(2);
        assert!(!courier.wait(LONG));
        assert!(begun.elapsed() < LONG / 2);

        go_on.send(()).expect("a listener");
        go_on.send(()).expect("a listener");
        while !courier.works(LONG) {
            thread::yield_now();
        }
        assert!(courier.wait(LONG));
    }

    /// The place can wake up after this process is gone, and then only what was sent counts.
    #[test]
    fn a_newer_value_is_sent_before_the_answer_to_an_older_one() {
        let (tell, told) = mpsc::channel();
        let (answers, answered) = mpsc::channel::<()>();
        let courier = Courier::with_answers(
            "test",
            move |value| tell.send(value).map_err(io::Error::other),
            move || answered.recv().map_err(io::Error::other),
        )
        .expect("threads");
        courier.give(1);
        assert_eq!(told.recv_timeout(LONG), Ok(1));
        courier.give(2);
        assert_eq!(told.recv_timeout(LONG), Ok(2));
        assert!(!courier.works(Duration::ZERO));
        answers.send(()).expect("a listener");
        assert!(!courier.wait(Duration::from_millis(20)));
        answers.send(()).expect("a listener");
        while !courier.works(Duration::ZERO) {
            thread::yield_now();
        }
        assert!(courier.wait(LONG));
        drop(answers);
        courier.give(3);
        assert!(!courier.wait(LONG));
    }

    /// The place can take the end of the way for the end of this process.
    #[test]
    fn a_wrong_answer_does_not_close_the_way_to_the_place() {
        let (tell, told) = mpsc::channel();
        let courier = Courier::with_answers(
            "test",
            move |value| tell.send(value).map_err(io::Error::other),
            || Err(io::Error::other("something else")),
        )
        .expect("threads");
        while courier.works(LONG) {
            thread::yield_now();
        }
        let closed = told.recv_timeout(Duration::from_millis(100));
        assert_eq!(closed, Err(mpsc::RecvTimeoutError::Timeout));
        courier.give(1);
        assert_eq!(told.recv_timeout(LONG), Ok(1));
        assert!(!courier.wait(LONG) && !courier.works(LONG));
        drop(courier);
        assert_eq!(
            told.recv_timeout(LONG),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn a_place_that_is_gone_is_known() {
        let courier =
            Courier::new("test", |_: u8| Err(io::Error::other("gone"))).expect("a thread");
        courier.give(1);
        assert!(!courier.wait(LONG));
        assert!(!courier.works(LONG));
    }

    #[test]
    fn a_place_that_hangs_is_known_also_when_nobody_waits_for_it() {
        let (go_on, gate) = mpsc::channel::<()>();
        let (tell, told) = mpsc::channel();
        let courier = Courier::new("test", move |_: u8| {
            tell.send(()).map_err(io::Error::other)?;
            gate.recv().map_err(io::Error::other)
        })
        .expect("a thread");
        assert!(courier.works(Duration::ZERO));
        courier.give(1);
        told.recv_timeout(LONG).expect("a value on its way");
        assert!(courier.works(LONG) && !courier.works(Duration::ZERO));
        go_on.send(()).expect("a listener");
        assert!(courier.wait(LONG) && courier.works(Duration::ZERO));
    }
}
