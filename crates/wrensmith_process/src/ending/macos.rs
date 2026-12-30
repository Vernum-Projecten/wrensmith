// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;

use rustix::process::{Pid, getsid};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use super::table::{Mark, Row};

/// Reads every process that the user may see.
///
/// # Errors
///
/// Returns an error when the system gives an empty list, which cannot be true.
pub(crate) fn all() -> io::Result<Vec<Row>> {
    let rows = read(ProcessesToUpdate::All)?;
    if rows.is_empty() {
        return Err(io::Error::other("the system gave no list of processes"));
    }
    Ok(rows)
}

/// Reads one process, or `None` when it is gone.
pub(crate) fn one(id: u32) -> Option<Row> {
    // NOTE: a process that cannot be read is not recognized, and then nothing touches it.
    read(ProcessesToUpdate::Some(&[sysinfo::Pid::from_u32(id)]))
        .ok()?
        .into_iter()
        .next()
}

/// Returns the same text always, because the moment of a start on macOS is a full date.
#[expect(clippy::unnecessary_wraps, reason = "on Linux it can be unknown")]
pub(crate) fn boot() -> Option<String> {
    Some(String::new())
}

fn read(which: ProcessesToUpdate<'_>) -> io::Result<Vec<Row>> {
    let mut system = System::new().map_err(io::Error::other)?;
    system.refresh_processes_specifics(which, true, ProcessRefreshKind::nothing());
    Ok(system
        .processes()
        .values()
        // The start of a process of another user cannot be read, so it cannot be recognized.
        .filter(|process| process.start_time() > 0)
        .filter_map(|process| {
            let id = process.pid().as_u32();
            // A process that ended and waits for its parent has no session.
            let session = getsid(Some(Pid::from_raw(i32::try_from(id).ok()?)?)).ok()?;
            Some(Row {
                mark: Mark {
                    id,
                    started: process.start_time(),
                },
                parent: process.parent().map_or(0, sysinfo::Pid::as_u32),
                session: u32::try_from(session.as_raw_nonzero().get()).ok()?,
            })
        })
        .collect())
}
