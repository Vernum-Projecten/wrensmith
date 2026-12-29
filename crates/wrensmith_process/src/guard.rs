// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Ends the programs of the app when the app itself is gone.
//!
//! macOS and Linux leave a program running when the one that started it is killed. So the app
//! starts itself a second time as a guard. The guard holds one end of a pipe. The system
//! closes the other end when the app ends, however that happens, and then the guard ends what
//! the app left. On Windows the system does this itself, and there is no guard.
//!
//! The program of the app has to begin with this:
//!
//! ```no_run
//! if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
//!     return;
//! }
//! ```

use std::ffi::OsString;

/// The argument that makes the app a guard.
pub(crate) const ARGUMENT: &str = "--wrensmith-guards-programs";

/// Stands guard when the arguments ask for it, and returns `true` when the guard is done.
///
/// Call it first in `main`, before a window or a log is opened.
#[must_use = "the program has to end when this was a guard"]
pub fn stand_when_asked(arguments: impl IntoIterator<Item = OsString>) -> bool {
    let asked = arguments
        .into_iter()
        .nth(1)
        .is_some_and(|argument| argument == ARGUMENT);
    #[cfg(unix)]
    if asked {
        unix::stand(std::io::stdin().lock());
    }
    asked
}

#[cfg(unix)]
mod unix {
    use std::io::{BufRead, Read};
    use std::sync::mpsc::{RecvTimeoutError, sync_channel};
    use std::time::Duration;

    use rustix::process::getppid;

    use crate::ending::Kin;
    use crate::records::{Record, end_all};

    /// How long the programs may take when they are asked to end.
    const POLITE: Duration = Duration::from_secs(3);
    /// How often to look whether the app is still there, besides waiting for the pipe.
    const LOOK: Duration = Duration::from_secs(2);
    /// No list is longer than this.
    const LONGEST: u64 = 4_000_000;

    /// Reads one list after another, and ends what the last one names when no more come.
    pub(super) fn stand(app: impl BufRead) {
        let parent = getppid();
        // Reading happens here and waiting in the thread, because the input stays with `main`.
        let (heard, last_list) = sync_channel::<Record>(16);
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let mut last: Option<Record> = None;
                loop {
                    match last_list.recv_timeout(LOOK) {
                        Ok(record) => last = Some(record),
                        // The pipe can stay open by accident in a program of the app.
                        Err(RecvTimeoutError::Timeout) if getppid() == parent => {}
                        Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
                    }
                }
                if let Some(record) = last {
                    end(&record);
                }
                // The other thread can still wait for the pipe, and there is nothing left to do.
                leave();
            });
            let mut app = app;
            loop {
                let mut line = Vec::new();
                match app.by_ref().take(LONGEST).read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                let Ok(record) = serde_json::from_slice(&line) else {
                    continue;
                };
                if heard.send(record).is_err() {
                    break;
                }
            }
            drop(heard);
        });
    }

    fn end(record: &Record) {
        let mut programs: Vec<Kin> = record
            .programs()
            .iter()
            .map(super::super::records::Recorded::kin)
            .collect();
        // Nobody listens to the guard. What stays is in the file for the next start.
        if let Err(error) = end_all(&mut programs, POLITE) {
            tracing::warn!(%error, "programs of the app that ended are still running");
        }
    }

    #[expect(
        clippy::exit,
        reason = "the guard is a process of its own, and this is its end"
    )]
    fn leave() {
        std::process::exit(0);
    }
}
