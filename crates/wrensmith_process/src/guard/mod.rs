// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Ends the programs of the app when the app itself is gone.
//!
//! macOS and Linux leave a program running when the one that started it is killed. So the app
//! starts itself a second time as a guard. The guard holds one end of a pipe. The system
//! closes the other end when the app ends, however that happens, and then the guard ends what
//! the app left. Someone who asks the guard to end, as `killall` and a log out do, often asks the
//! app at the same moment, so the guard waits a short time for the app and does its work first.
//! On Windows the system does this itself, and there is no guard.
//!
//! The program of the app has to begin with this:
//!
//! ```no_run
//! if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
//!     return;
//! }
//! ```

#[cfg(unix)]
mod stand;

use std::ffi::OsString;

/// The argument that makes the app a guard.
pub(crate) const ARGUMENT: &str = "--wrensmith-guards-programs";

/// What the guard says after each list that it has taken.
#[cfg(unix)]
pub(crate) const ANSWER: u8 = b'.';

/// Stands guard when the arguments ask for it, and returns `true` when the guard is done.
///
/// Call it first in `main`, before a window or a log is opened and before anything is printed.
/// The guard answers the app through its output.
#[must_use = "the program has to end when this was a guard"]
pub fn stand_when_asked(arguments: impl IntoIterator<Item = OsString>) -> bool {
    let asked = arguments
        .into_iter()
        .nth(1)
        .is_some_and(|argument| argument == ARGUMENT);
    #[cfg(unix)]
    if asked {
        stand::stand(std::io::stdin().lock(), std::io::stdout());
    }
    asked
}
