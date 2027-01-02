// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use tracing::error;

/// Takes a word of every panic while somebody listens.
static LISTENER: Mutex<Option<Sender<Panic>>> = Mutex::new(None);

/// The longest time that a panic waits for the one who listens. It has to look at the graphics
/// card, and then tell the app. What it needs for that can be locked by the thread that waits.
const LONGEST: Duration = Duration::from_secs(2);

/// The name of the thread that listens. It cannot wait for itself.
pub(super) const LISTENS: &str = "panics";

/// A panic that waits.
pub(super) struct Panic(Sender<()>);

impl Panic {
    pub(super) fn go_on(self) {
        if self.0.send(()).is_err() {
            // NOTE: our own design; the panic waited too long already.
        }
    }
}

/// The panics of all threads, one after the other, until it is dropped.
///
/// A panic can end the process before anyone catches it: when something panics again while the
/// first one clears up, Rust aborts. So the reason has to get out before the clearing up.
pub(super) struct Panics(Receiver<Panic>);

impl Panics {
    pub(super) fn listen() -> (Self, Listening) {
        let (tell, panics) = channel();
        *LISTENER.lock().unwrap_or_else(PoisonError::into_inner) = Some(tell);
        (Self(panics), Listening)
    }

    pub(super) fn next(&self) -> Option<Panic> {
        self.0.recv().ok()
    }
}

/// Ends [`Panics`] when it is dropped.
pub(super) struct Listening;

impl Drop for Listening {
    fn drop(&mut self) {
        *LISTENER.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

thread_local! {
    /// Whether this thread runs code of a game that may fail, and somebody catches it.
    static IS_CAUGHT: Cell<bool> = const { Cell::new(false) };
}

/// Runs code of a game that no picture needs, such as what makes a start value. Returns nothing when it panics, and the
/// engine goes on.
pub(crate) fn survive<T>(what: impl FnOnce() -> T) -> Option<T> {
    IS_CAUGHT.set(true);
    let made = panic::catch_unwind(AssertUnwindSafe(what));
    IS_CAUGHT.set(false);
    made.ok()
}

/// Writes the place of every panic to the log, and lets it wait for the one who listens.
///
/// The text of a panic stays out, because it can hold values of the project: a failed `unwrap`
/// prints its error. A development build prints it as Rust always does.
pub(super) fn describe_panics() {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |panic| {
        let thread = thread::current();
        let thread = thread.name().unwrap_or("without a name");
        if let Some(place) = panic.location() {
            error!(%place, thread, "a panic");
        } else {
            error!(thread, "a panic at an unknown place");
        }
        if cfg!(debug_assertions) {
            before(panic);
        }
        if thread != LISTENS && !IS_CAUGHT.get() {
            wait_for_listener();
        }
    }));
}

fn wait_for_listener() {
    // In one statement, so the lock is free again and other threads that panic wait beside this one.
    let listener = LISTENER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let (go_on, answer) = channel();
    if listener.is_some_and(|tell| tell.send(Panic(go_on)).is_ok())
        && answer.recv_timeout(LONGEST).is_err()
    {
        error!("nobody looked at the panic in time");
    }
}
