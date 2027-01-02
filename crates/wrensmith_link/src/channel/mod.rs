// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The place where another process of ours comes to the app: a Unix socket, or a named pipe on Windows.
//!
//! Only the user can open it. It has a new random name for every start. The engine comes here, and so
//! does the small part of the app that Git starts when it needs a password.

#[cfg(windows)]
pub mod rights;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::fmt;
use std::io::{self, Read, Write as _};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::awake::Patience;

#[cfg(unix)]
pub use unix::{Listener, Stream};
#[cfg(windows)]
pub use windows::{Listener, Stream};

/// How much the connection for pictures can hold on its way. Measured on macOS and Linux: with
/// 8 KiB, which macOS gives by itself, 55 large pictures arrive in a second, and with this 120.
pub(crate) const ROOM_FOR_PICTURES: usize = 1024 * 1024;

/// The path of a socket, or the name of a pipe.
///
/// Whoever knows it can come in, so it never reaches a log.
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Address(String);

impl Address {
    /// Takes an address that this process was given. [`Stream::connect`] checks it.
    #[must_use]
    pub const fn given(text: String) -> Self {
        Self(text)
    }

    /// Returns the address, to give it to a process of ours.
    #[must_use]
    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }

    /// Returns the address when it leads to a place on this computer.
    fn here(&self) -> io::Result<&str> {
        let here = if cfg!(windows) {
            self.0.starts_with(r"\\.\pipe\")
        } else {
            self.0.starts_with('/')
        };
        here.then_some(self.0.as_str())
            .ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Address")
    }
}

impl Stream {
    /// Tells the engine on the connection for pictures that the app is gone. It hears that also
    /// when nobody takes the messages on the other one.
    ///
    /// Closing says the same on Unix. A pipe of Windows stays open while a thread of this process
    /// still waits at it, or while something in it is unread.
    pub(crate) fn say_gone(&self) {
        // Nothing else goes this way, so there is room. It fails when the engine is gone.
        drop((&*self).write_all(&[0]));
    }
}

/// Reads from a connection with one time limit for everything together. A limit for each read
/// would let the other side send one byte at a time for ever.
#[derive(Debug)]
pub struct Timed<'a> {
    stream: &'a Stream,
    patience: Patience,
}

impl<'a> Timed<'a> {
    /// Starts the time.
    #[must_use]
    pub fn new(stream: &'a Stream, limit: Duration) -> Self {
        let patience = Patience::new(limit);
        Self { stream, patience }
    }
}

impl Read for Timed<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            let wait = self.patience.next_wait().ok_or(io::ErrorKind::TimedOut)?;
            if let Some(read) = self.stream.read_within(buffer, wait)? {
                return Ok(read);
            }
        }
    }
}

/// Makes a name that nobody can guess, so nobody can wait at it before us.
fn random_name() -> io::Result<String> {
    Ok(format!("{:016x}", getrandom::u64().map_err(no_random)?))
}

/// Says in the words of the standard library that the system gave no random number.
pub(crate) fn no_random(error: getrandom::Error) -> io::Error {
    let number = error.raw_os_error();
    number.map_or_else(
        || io::Error::other(error.to_string()),
        io::Error::from_raw_os_error,
    )
}
