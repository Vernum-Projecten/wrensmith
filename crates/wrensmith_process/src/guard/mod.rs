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
//! macOS also needs the app for each start. There the app starts in the new process, goes to the
//! folder of the program and becomes that program. The new process then never runs code of the
//! app that was copied while another thread was busy, which ends some of them.
//!
//! The program of the app has to begin with this. Without it no program starts on macOS:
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

/// Does the work that the arguments ask for, and returns `true` when there is no more to do.
///
/// That is to stand guard, or to become a program on macOS.
///
/// Call it first in `main`, before a window or a log is opened and before anything is printed.
/// The guard answers the app through its output.
#[must_use = "the program has to end when this returns `true`"]
pub fn stand_when_asked(arguments: impl IntoIterator<Item = OsString>) -> bool {
    let mut arguments = arguments.into_iter().skip(1);
    let first = arguments.next();
    #[cfg(target_os = "macos")]
    if first.as_deref() == Some(crate::launch::ARGUMENT.as_ref()) {
        crate::launch::become_program(arguments);
        return true;
    }
    let asked = first.is_some_and(|argument| argument == ARGUMENT);
    #[cfg(unix)]
    if asked {
        stand::stand(std::io::stdin().lock(), std::io::stdout());
    }
    asked
}
