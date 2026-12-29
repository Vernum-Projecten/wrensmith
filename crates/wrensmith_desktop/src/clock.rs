// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::SystemTime;

use jiff::Timestamp;

/// Tells the time. Pass [`SystemTime::now`], and a fixed time in a test.
pub type Clock = fn() -> SystemTime;

/// Turns a time of the system into one that can be written. A clock that is far off gives
/// the nearest end of what can be written.
pub(crate) fn timestamp(time: SystemTime) -> Timestamp {
    Timestamp::try_from(time).unwrap_or(if time < SystemTime::UNIX_EPOCH {
        Timestamp::MIN
    } else {
        Timestamp::MAX
    })
}
