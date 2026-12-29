// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use serde::{Deserialize, Serialize};

/// Tells one process from every other one.
///
/// The system gives the number of a process that ended to a new one. The moment at which a
/// process started tells the two apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Mark {
    pub(crate) id: u32,
    /// In steps of the clock since the computer started on Linux, in seconds on macOS.
    pub(crate) started: u64,
}

/// Is one living process. One that ended and only waits for its parent is not in the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) mark: Mark,
    pub(crate) parent: u32,
    pub(crate) session: u32,
}

#[cfg(target_os = "linux")]
use super::linux::all;
#[cfg(target_os = "linux")]
pub(crate) use super::linux::{boot, one};
#[cfg(target_os = "macos")]
use super::macos::all;
#[cfg(target_os = "macos")]
pub(crate) use super::macos::{boot, one};

/// Is a list of all processes, and the moment just before it was read.
#[derive(Clone)]
pub(crate) struct Table {
    pub(crate) rows: Arc<[Row]>,
    pub(crate) read_at: Instant,
}

/// Returns a list that was read at or after a moment.
///
/// Reading takes some milliseconds. When many programs end together they all ask for it, and
/// then one list serves everyone who asked before it was read.
pub(crate) fn since(moment: Instant) -> io::Result<Table> {
    static LAST: Mutex<Option<Table>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(table) = &*last
        && table.read_at >= moment
    {
        return Ok(table.clone());
    }
    let read_at = Instant::now();
    let table = Table {
        rows: all()?.into(),
        read_at,
    };
    *last = Some(table.clone());
    Ok(table)
}

#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests {
    use super::*;

    #[test]
    fn a_list_serves_everyone_who_asked_before_it_was_read() -> io::Result<()> {
        let asked = Instant::now();
        let first = since(asked)?;
        let second = since(asked)?;
        // Other tests can have read a newer one in between, and an older one is never given.
        assert!(first.read_at >= asked && second.read_at >= first.read_at);
        let later = Instant::now();
        assert!(since(later)?.read_at >= later);
        Ok(())
    }
}
