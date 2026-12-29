// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One app at a time: a second start hands over what to open, and ends (DSK-14).
//!
//! The first process keeps a file in the data folder locked. The system takes the lock away
//! when the process ends, so a crash never blocks the next start. The first one listens on a
//! Unix socket or a named pipe with a new random name, which it writes to a file that only
//! the user can read. A development build has another data folder, so it never answers a
//! released app.

mod address;
mod first;
mod message;
mod second;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows_access;
mod wire;

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use wrensmith_project::{Folders, SaveError, create_private_folder};

use address::Address;
pub use first::{First, Incoming};
use message::Answer;
pub use message::{Request, RequestError};
use second::Asked;

/// How long a second start waits for the first app. A person should not wait longer.
pub const USUAL_LIMIT: Duration = Duration::from_secs(5);

/// How long to wait before looking again at a first process that is starting or ending.
const PAUSE: Duration = Duration::from_millis(25);

/// What this process is.
#[derive(Debug)]
#[non_exhaustive]
pub enum Start {
    /// The app did not run yet. Keep the value until the app ends, and open the request.
    First(First),
    /// The app runs already and took the request. End this process.
    HandedOver {
        /// The number of the first process.
        process: u32,
    },
    /// The app runs already, and did not take the request in time. Tell the user.
    NoAnswer {
        /// The number of the first process, when it is known.
        process: Option<u32>,
    },
    /// The app runs already in a version that does not understand this one, which happens
    /// after an update. Ask the user to end it.
    OtherVersion {
        /// The number of the first process.
        process: u32,
    },
}

/// The start could not find out whether the app runs already. Starting anyway is fine.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StartError {
    /// The lock file cannot be used.
    #[error("the lock {} cannot be used", .path.display())]
    Lock {
        /// The lock file.
        path: PathBuf,
        /// What the system answered.
        #[source]
        source: io::Error,
    },
    /// There is no place where a second start could reach this process.
    #[error("no socket or pipe could be made")]
    Listen(#[source] io::Error),
    /// The address for a second start could not be written.
    #[error("the address of this process cannot be saved")]
    Address(#[source] SaveError),
}

/// Finds out whether the app runs already, and hands over `request` when it does.
///
/// Call it before anything else.
///
/// `before_handing_over` gets the number of the first process just before that one hears of
/// the request. On Windows, call `AllowSetForegroundWindow` with it there: the first app can
/// only come to the front when this process, which the user just started, allows it. It can be
/// called more than once, when the first process ends and another one takes its place.
///
/// `on_request` gets what later starts ask, on a thread of its
/// own, so it must be able to wait there until the interface is ready. It takes a request
/// with [`Incoming::take`], from the interface thread: only then does the second process
/// know that the app is alive and end.
///
/// # Errors
///
/// Returns an error when the data folder or a socket cannot be used.
pub fn start(
    folders: &Folders,
    request: &Request,
    limit: Duration,
    mut before_handing_over: impl FnMut(u32),
    on_request: impl Fn(Incoming) + Send + Sync + 'static,
) -> Result<Start, StartError> {
    let folder = folders.data().join("start");
    let end = Instant::now().checked_add(limit);
    let mut process = None;
    loop {
        if let Some(lock) = lock(&folder.join("lock"))? {
            return First::listen(lock, &folder, folders, on_request).map(Start::First);
        }
        let left = end.map_or(limit, |end| end.saturating_duration_since(Instant::now()));
        // No address, or nobody at it: the first process is just starting or just ending.
        if let Some(address) = Address::read(&folder) {
            process = Some(address.process);
            match second::ask(&address, request, left, &mut before_handing_over) {
                Asked::Answered { answer, process } => match answer {
                    Answer::Taken => return Ok(Start::HandedOver { process }),
                    Answer::OtherVersion => return Ok(Start::OtherVersion { process }),
                    Answer::NotTaken | Answer::NotUnderstood | Answer::Unknown => {
                        let process = Some(process);
                        return Ok(Start::NoAnswer { process });
                    }
                    // The place comes free in a moment.
                    Answer::Ending => {}
                },
                Asked::TooLate => return Ok(Start::NoAnswer { process }),
                Asked::NobodyThere => {}
            }
        }
        if left.is_zero() {
            return Ok(Start::NoAnswer { process });
        }
        thread::sleep(PAUSE.min(left));
    }
}

/// Takes the lock of the first process, or nothing when another process has it.
fn lock(path: &std::path::Path) -> Result<Option<File>, StartError> {
    let error = |source| StartError::Lock {
        path: path.to_owned(),
        source,
    };
    if let Some(folder) = path.parent() {
        create_private_folder(folder).map_err(error)?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    let file = options.open(path).map_err(error)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(source)) => Err(error(source)),
    }
}
