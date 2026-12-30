// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The place where the engine comes to the app: a Unix socket, or a named pipe on Windows.
//!
//! Only the user can open it. It has a new random name for every start.

#[cfg(windows)]
pub mod rights;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::fmt;
use std::io;

use serde::{Deserialize, Serialize};

#[cfg(unix)]
pub(crate) use unix::{Listener, Stream};
#[cfg(windows)]
pub(crate) use windows::{Listener, Stream};

/// How much the connection for pictures can hold on its way. Measured on macOS and Linux: with
/// 8 KiB, which macOS gives by itself, 55 large pictures arrive in a second, and with this 120.
pub(crate) const ROOM_FOR_PICTURES: usize = 1024 * 1024;

/// The path of a socket, or the name of a pipe.
#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub(crate) struct Address(String);

impl Address {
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

/// Makes a name that nobody can guess, so nobody can wait at it before us.
fn random_name() -> io::Result<String> {
    Ok(format!("{:016x}", getrandom::u64()?))
}
