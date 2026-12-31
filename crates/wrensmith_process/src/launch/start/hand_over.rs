// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, PipeReader, PipeWriter, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use super::order::{READY, UNKNOWN};
use crate::launch::{App, AppProblem, Life};

/// How long the app may take to become the program. It takes about 10 ms.
///
/// A computer that stands still can take much longer. 10 seconds were not enough for a Mac with a guard
/// against malware under full load, and then a command fails that has nothing wrong. With much more, a
/// file of the app that hangs would hold up everything, because one command can start several programs.
const ANSWERS_WITHIN: Duration = Duration::from_secs(30);

/// Is a new process that is still the app, and waits for its order.
///
/// When this is dropped, or when the app ends, the process hears that no order comes, and ends.
pub(in crate::launch) struct Waiting {
    pub(super) order: Vec<u8>,
    pub(super) to: PipeWriter,
    pub(super) from: PipeReader,
    /// The file of the app that was started.
    pub(super) place: PathBuf,
}

impl Waiting {
    /// Gives the process its order, and waits until it is the program.
    ///
    /// When that fails, the process is ended.
    pub(in crate::launch) fn hand_over(self, life: &Life, app: &App) -> io::Result<()> {
        hand_over(life, self.order, self.to, self.from).map_err(|error| {
            // A number of the system is about the program, and not about the app.
            if error.raw_os_error().is_some() {
                error
            } else {
                or_moved(error, app, &self.place)
            }
        })
    }
}

/// Says that the app was moved when it is not at `place` any more, and else what went wrong.
pub(super) fn or_moved(problem: io::Error, app: &App, place: &Path) -> io::Error {
    if app.is_at(place) {
        problem
    } else {
        io::Error::other(AppProblem::Moved)
    }
}

fn hand_over(
    life: &Life,
    order: Vec<u8>,
    mut to: PipeWriter,
    mut from: PipeReader,
) -> io::Result<()> {
    let (says, hears) = mpsc::channel();
    // The app cannot be kept waiting by a process that hangs, or by another program that holds
    // the pipe. This thread then stays until the pipe closes.
    thread::spawn(move || {
        // One that ended already says so with its answer.
        drop(to.write_all(&order));
        drop(to);
        let mut answer = Vec::new();
        drop(says.send(from.read_to_end(&mut answer).map(|_| answer)));
    });
    let answer = hears
        .recv_timeout(ANSWERS_WITHIN)
        .unwrap_or_else(|_| Err(io::Error::other(AppProblem::Silent)));
    if matches!(answer.as_deref(), Ok([READY])) {
        return Ok(());
    }
    // One that says nothing and stays is no app, and nobody else would end it.
    let ended = life.end(Duration::ZERO).map_err(io::Error::other)?;
    Err(match answer?.split_first() {
        Some((&READY, error)) => <[u8; 4]>::try_from(error)
            .map_or_else(io::Error::other, |error| {
                io::Error::from_raw_os_error(i32::from_ne_bytes(error))
            }),
        Some((&UNKNOWN, _)) => io::Error::other(AppProblem::Moved),
        _ => io::Error::other(AppProblem::Ended(ended)),
    })
}
