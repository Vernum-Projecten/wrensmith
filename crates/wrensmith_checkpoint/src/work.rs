// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;

use crate::StoreError;

/// What a long piece of work is doing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Step {
    /// It waits for another session that uses the same checkpoints.
    Waiting,
    /// It looks which files there are.
    Looking,
    /// It reads the files that changed.
    Reading,
    /// It compares the files that go with what the store has of them.
    Checking,
    /// It gets the earlier files ready, and nothing in the project has changed yet.
    Preparing,
    /// It changes the project. This cannot be stopped, and takes a moment.
    Changing,
    /// It gives a project a copy of the checkpoints that the user chose.
    Copying,
    /// It removes what no checkpoint needs any more.
    Cleaning,
}

/// How far a piece of work is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Progress {
    /// What it is doing.
    pub step: Step,
    /// How many files are done in this step.
    pub done: u64,
    /// How many there are, when that is known.
    pub total: Option<u64>,
}

/// Follows a piece of work, and can stop it.
///
/// Both functions are called often and from more than one thread, so they have to answer at once.
#[derive(Clone, Copy)]
pub struct Work<'a> {
    progress: &'a (dyn Fn(Progress) + Sync),
    goes_on: &'a (dyn Fn() -> bool + Sync),
}

impl std::fmt::Debug for Work<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Work")
    }
}

impl<'a> Work<'a> {
    /// Tells `progress` how far it is, and stops when `goes_on` says no.
    #[must_use]
    pub fn new(
        progress: &'a (dyn Fn(Progress) + Sync),
        goes_on: &'a (dyn Fn() -> bool + Sync),
    ) -> Self {
        Self { progress, goes_on }
    }

    pub(crate) fn tell(&self, step: Step, done: u64, total: Option<u64>) {
        (self.progress)(Progress { step, done, total });
    }

    pub(crate) fn goes_on(&self) -> bool {
        (self.goes_on)()
    }

    pub(crate) fn check(&self) -> Result<(), StoreError> {
        if self.goes_on() {
            Ok(())
        } else {
            Err(StoreError::Stopped)
        }
    }
}

/// More threads than this do not make a disk faster.
const MOST_THREADS: usize = 8;

/// This many results wait at most for the one that takes them.
const WAITING: usize = 32;

/// Does something with each item in several threads, and takes the results in this one.
///
/// It ends early when `take` gives an error or the work stops. Ask [`Work::check`] afterwards.
pub(crate) fn in_threads<I: Send, R: Send, E>(
    items: impl Iterator<Item = I> + Send,
    work: &Work<'_>,
    act: impl Fn(I) -> R + Sync,
    mut take: impl FnMut(R) -> Result<(), E>,
) -> Result<(), E> {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let queue = Mutex::new(items);
    let (send, receive) = mpsc::sync_channel(WAITING);
    thread::scope(|scope| {
        for _ in 0..threads.min(MOST_THREADS) {
            let (send, queue, act) = (send.clone(), &queue, &act);
            scope.spawn(move || {
                while work.goes_on() {
                    let next = queue.lock().unwrap_or_else(PoisonError::into_inner).next();
                    let Some(item) = next else { return };
                    // Nobody listens any more after an error.
                    if send.send(act(item)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(send);
        receive.into_iter().try_for_each(&mut take)
    })
}
