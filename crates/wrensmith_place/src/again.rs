// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::thread;
use std::time::Duration;

/// How long to wait before each new look, in milliseconds. Together it is less than a second.
const PAUSES: [u64; 6] = [10, 20, 40, 80, 160, 320];

/// Looks again while the answer can be one that passes: a virus scanner holds a file, too many files are
/// open, or Linux does not know the name of a disk yet.
///
/// The app and the engine both hold to this before they say that something of a project cannot be read. It
/// waits on this thread, so never call it on the one of the interface.
///
/// # Errors
///
/// Returns the first error that does not pass, or the last one.
pub fn look_again<T, E>(
    mut look: impl FnMut() -> Result<T, E>,
    passes: impl Fn(&E) -> bool,
) -> Result<T, E> {
    for pause in PAUSES {
        match look() {
            Err(error) if passes(&error) => thread::sleep(Duration::from_millis(pause)),
            seen => return seen,
        }
    }
    look()
}

#[cfg(test)]
mod tests {
    use super::{PAUSES, look_again};

    #[test]
    fn only_what_passes_is_looked_at_again() {
        for (answers, expected, looks) in [
            (vec![Ok(1)], Ok(1), 1),
            (vec![Err("busy"), Err("busy"), Ok(2)], Ok(2), 3),
            (vec![Err("busy"), Err("gone")], Err("gone"), 2),
            (vec![Err("busy"); 9], Err("busy"), PAUSES.len() + 1),
        ] {
            let mut asked = 0;
            let mut answers = answers.into_iter();
            let seen = look_again(
                || {
                    asked += 1;
                    answers.next().unwrap()
                },
                |error| *error == "busy",
            );
            assert_eq!(seen, expected);
            assert_eq!(asked, looks, "{expected:?}");
        }
    }
}
