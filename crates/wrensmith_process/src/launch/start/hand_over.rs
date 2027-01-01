// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io::{self, PipeReader, PipeWriter, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::order::{AROUND, HERE, READY, UNKNOWN};
use crate::launch::spawn::{GoesOn, stopped};
use crate::launch::{App, AppProblem, Life, Refused};

/// How often to look whether somebody still wants the program.
const LOOK: Duration = Duration::from_millis(20);

type Hears = Receiver<io::Result<Vec<u8>>>;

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
    /// When that fails, the process is ended. When `goes_on` says no before the process is there to take its
    /// order, it never gets one, so the program never runs.
    pub(in crate::launch) fn hand_over(
        self,
        life: &Life,
        app: &App,
        goes_on: GoesOn<'_>,
    ) -> io::Result<()> {
        let place = self.place.clone();
        self.become_the_program(life, app, goes_on)
            .map_err(|error| {
                if is_refusal(&error) {
                    error
                } else {
                    or_moved(error, app, &place)
                }
            })
    }

    fn become_the_program(self, life: &Life, app: &App, goes_on: GoesOn<'_>) -> io::Result<()> {
        let begun = Instant::now();
        let (gives, hears) = talk(self.to, self.from)?;
        let hear = || loop {
            if !goes_on() {
                return Err(stopped());
            }
            let left = app.limit().saturating_sub(begun.elapsed());
            match hears.recv_timeout(left.min(LOOK)) {
                Ok(said) => return said,
                Err(RecvTimeoutError::Timeout) if !left.is_zero() => {}
                Err(_) => return Err(io::Error::other(AppProblem::Silent)),
            }
        };
        let answer = hear().and_then(|first| {
            if first != [HERE] {
                return Ok(first);
            }
            // Fails when the process ended meanwhile, and then the next answer says so.
            if goes_on() && gives.send(self.order).is_err() {
                tracing::debug!("the new process is gone before it got its order");
            }
            hear()
        });
        if matches!(answer.as_deref(), Ok([READY])) {
            return Ok(());
        }
        // One that says nothing and stays is no app, and nobody else would end it.
        let ended = life.end(Duration::ZERO).map_err(io::Error::other)?;
        Err(match answer?.split_first() {
            Some((&READY, &[a, b, c, d])) => io::Error::other(Refused(of_the_system([a, b, c, d]))),
            Some((&READY, &[a, b, c, d, AROUND])) => of_the_system([a, b, c, d]),
            Some((&UNKNOWN, _)) => io::Error::other(AppProblem::Moved),
            _ => io::Error::other(AppProblem::Ended(ended)),
        })
    }
}

fn is_refusal(error: &io::Error) -> bool {
    let inner = error.get_ref();
    inner.is_some_and(|inner| inner.downcast_ref::<Refused>().is_some())
}

fn of_the_system(number: [u8; 4]) -> io::Error {
    io::Error::from_raw_os_error(i32::from_ne_bytes(number))
}

/// Says that the app was moved when it is not at `place` any more, and else what went wrong.
pub(super) fn or_moved(problem: io::Error, app: &App, place: &Path) -> io::Error {
    if app.is_at(place) {
        problem
    } else {
        io::Error::other(AppProblem::Moved)
    }
}

/// Reads what the process says, and gives it the order when one is sent.
///
/// The app cannot be kept waiting by a process that hangs, or by another program that holds the pipe. So a
/// thread does this, and it stays until the pipe closes. Without an order the process hears that none comes.
fn talk(mut to: PipeWriter, mut from: PipeReader) -> io::Result<(Sender<Vec<u8>>, Hears)> {
    let (gives, wants) = mpsc::channel::<Vec<u8>>();
    let (says, hears) = mpsc::channel();
    thread::Builder::new().name("order".into()).spawn(move || {
        let mut first = Vec::new();
        let read = (&mut from).take(1).read_to_end(&mut first);
        // Nobody hears it when the start was given up.
        drop(says.send(read.map(|_| first)));
        let Ok(order) = wants.recv() else {
            return;
        };
        // One that ended already says so with its answer.
        drop(to.write_all(&order));
        drop(to);
        let mut answer = Vec::new();
        drop(says.send(from.read_to_end(&mut answer).map(|_| answer)));
    })?;
    Ok((gives, hears))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A process that is there only gets the order when somebody sends it. Without one, it hears the end.
    #[test]
    fn a_process_that_nobody_wants_reads_no_order() {
        for order in [None, Some(b"an order".to_vec())] {
            let (mut theirs, to) = io::pipe().expect("a pipe");
            let (from, mut answers) = io::pipe().expect("a pipe");
            let (gives, hears) = talk(to, from).expect("a thread");
            answers.write_all(&[HERE]).expect("a pipe");
            let first = hears.recv().expect("a word").expect("no error");
            assert_eq!(first, [HERE]);
            let expected = order.clone().unwrap_or_default();
            if let Some(order) = order {
                gives.send(order).expect("a thread");
            }
            drop(gives);
            let mut read = Vec::new();
            theirs.read_to_end(&mut read).expect("an end");
            assert_eq!(read, expected);
        }
    }
}
