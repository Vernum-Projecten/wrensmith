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
//! macOS and Linux also need the app for each start. The app starts in the new process, waits for
//! its order and becomes the program that this names. The order comes after the guard knows the
//! process, and never when the app is gone, so no program runs that nobody knows. On macOS this also
//! keeps code of the app out of a copy that `fork` made, which the system ends at times. And only
//! the new process itself can take a terminal.
//!
//! The program of the app has to begin with this. Without it,
//! [`Programs::open`](crate::Programs::open) refuses to work in the second one:
//!
//! ```no_run
//! if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
//!     return;
//! }
//! ```

#[cfg(unix)]
mod stand;

use std::ffi::OsString;

/// The argument that makes the app start a program in its own place, on macOS and Linux.
pub(crate) const BECOMES: &str = "--wrensmith-becomes-program";

/// The argument that makes the app a guard.
pub(crate) const GUARDS: &str = "--wrensmith-guards-programs";

/// What the guard says after each list that it has taken.
#[cfg(unix)]
pub(crate) const ANSWER: u8 = b'.';

/// Does the work that the arguments ask for, and returns `true` when there is no more to do.
///
/// That is to stand guard, or to become a program.
///
/// Call it first in `main`, before a window or a log is opened and before anything is printed.
/// The guard answers the app through its output.
#[must_use = "the program has to end when this returns `true`"]
pub fn stand_when_asked(arguments: impl IntoIterator<Item = OsString>) -> bool {
    let mut arguments = arguments.into_iter().skip(1);
    let first = arguments.next();
    if first.as_deref() == Some(BECOMES.as_ref()) {
        #[cfg(unix)]
        crate::launch::become_program(arguments.next());
        return true;
    }
    let asked = first.is_some_and(|argument| argument == GUARDS);
    #[cfg(unix)]
    if asked {
        stand::stand(std::io::stdin().lock(), std::io::stdout());
    }
    asked
}

/// Says whether this process was started for the work of [`stand_when_asked`].
///
/// An app that forgets to call that would otherwise start itself for ever.
pub(crate) fn is_asked(arguments: impl IntoIterator<Item = OsString>) -> bool {
    arguments
        .into_iter()
        .any(|argument| argument == GUARDS || argument == BECOMES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_that_forgot_the_question_is_known() {
        let asked = |arguments: &[&str]| is_asked(arguments.iter().map(OsString::from));
        assert!(asked(&["app", "--wrensmith-guards-programs"]));
        assert!(asked(&["app", "--wrensmith-becomes-program", "1"]));
        assert!(!asked(&["app", "my game"]));
    }
}
