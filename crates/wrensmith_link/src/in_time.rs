// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Limits for tests, so that one that hangs says where.

use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::app::tests::LONG;

/// Waits for a thread, and says which one when it does not end.
pub(crate) fn finish<T>(what: &str, thread: JoinHandle<T>) -> T {
    let start = Instant::now();
    while !thread.is_finished() {
        assert!(start.elapsed() < LONG, "this does not end: {what}");
        thread::sleep(Duration::from_millis(1));
    }
    let ended = thread.join();
    ended.unwrap_or_else(|_| panic!("this panicked: {what}"))
}

/// Does something that promises to end, and says which one when it does not.
pub(crate) fn in_time<T: Send + 'static>(
    what: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    finish(what, thread::spawn(work))
}
