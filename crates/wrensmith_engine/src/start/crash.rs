// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::panic;
use std::thread;

use tracing::error;

/// Writes the place of every panic to the log.
///
/// The text of a panic stays out, because it can hold values of the project: a failed `unwrap`
/// prints its error. A development build prints it as Rust always does.
pub(super) fn describe_panics() {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |panic| {
        let thread = thread::current();
        let thread = thread.name().unwrap_or("without a name");
        if let Some(place) = panic.location() {
            error!(%place, thread, "a panic");
        } else {
            error!(thread, "a panic at an unknown place");
        }
        if cfg!(debug_assertions) {
            before(panic);
        }
    }));
}
