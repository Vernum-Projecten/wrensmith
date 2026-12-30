// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::ending::Ended;
use crate::launch::{EndError, Kept, Life, Pipe, PipeWriter, Stage, Started};

/// Is a program that was started. Dropping it ends the program at once.
///
/// [`Running::wait`] and [`Running::end`] wait, so call them outside the interface thread. The
/// other methods and dropping this never wait.
#[derive(Debug)]
#[must_use = "dropping it ends the program"]
pub struct Running {
    started: Started,
}

impl Running {
    pub(super) fn new(started: Started) -> Self {
        Self { started }
    }

    /// Returns the number that the system gave the program.
    ///
    /// Only show it. The system gives it to another program later.
    #[must_use]
    pub fn id(&self) -> u32 {
        self.started.life.id()
    }

    /// Takes the input, when [`Input::Open`](crate::Input::Open) was asked for.
    pub fn take_input(&mut self) -> Option<PipeWriter> {
        self.started.input.take()
    }

    /// Returns the output that is kept, with [`Output::Keep`](crate::Output::Keep).
    #[must_use]
    pub fn output(&self) -> Option<&Kept> {
        self.started.output.kept()
    }

    /// Returns the error output that is kept, with [`Output::Keep`](crate::Output::Keep).
    #[must_use]
    pub fn errors(&self) -> Option<&Kept> {
        self.started.errors.kept()
    }

    /// Takes the output to read it yourself, with [`Output::Direct`](crate::Output::Direct).
    pub fn take_output(&mut self) -> Option<Pipe> {
        self.started.output.take_pipe()
    }

    /// Takes the error output to read it yourself, with
    /// [`Output::Direct`](crate::Output::Direct).
    pub fn take_errors(&mut self) -> Option<Pipe> {
        self.started.errors.take_pipe()
    }

    /// Returns how the program ended, or `None` while it runs.
    ///
    /// Something that it started can still run. That ends with this value or with the app.
    #[must_use]
    pub fn ended(&self) -> Option<Ended> {
        self.started.life.ended()
    }

    /// Says whether the program ended and left nothing behind that still runs.
    ///
    /// Keep this value while it says no and that rest may go on, as with a helper of Git that
    /// remembers a password for some minutes.
    #[must_use]
    pub fn is_gone(&self) -> bool {
        matches!(self.started.life.stage(), Stage::Gone(_))
    }

    /// Waits until the program ends, and returns `None` when it still runs after `limit`.
    #[must_use]
    pub fn wait(&self, limit: Duration) -> Option<Ended> {
        self.started.life.wait(limit)
    }

    /// Ends the program and everything that it started.
    ///
    /// It is asked first, and its input ends. What is left after `limit` is ended by the
    /// system. On Windows only a program with a window hears that it is asked.
    ///
    /// # Errors
    ///
    /// Returns an [`EndError`] when a process stays or the processes cannot be listed.
    pub fn end(&mut self, limit: Duration) -> Result<Ended, EndError> {
        drop(self.started.input.take());
        self.started.life.end(limit)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        end_in_the_background(&self.started.life);
    }
}

/// Ends a program at once, without waiting for it.
pub(super) fn end_in_the_background(life: &Arc<Life>) {
    if matches!(life.stage(), Stage::Gone(_)) {
        return;
    }
    let ending = Arc::clone(life);
    // The owner can be dropped in the interface thread, which never waits.
    if let Err(error) = thread::Builder::new()
        .name("ending a program".into())
        .spawn(move || end_now(&ending))
    {
        tracing::warn!(%error, "a program is ended without a thread of its own");
        end_now(life);
    }
}

fn end_now(life: &Life) {
    if let Err(error) = life.end(Duration::ZERO) {
        tracing::warn!(id = life.id(), %error, "a program that nobody uses is still running");
    }
}
