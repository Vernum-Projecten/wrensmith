// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::time::Duration;

/// Is a moment as somebody says it, seen from now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct When {
    /// What to say. The words of the app go around it.
    pub words: Words,
    /// The whole day and time, such as "30 January 2027 at 14:05". A screen reader and a tip say this.
    pub full: String,
    /// After how long to ask again, or `None` when the words stay right.
    ///
    /// It is never more than a minute, because the computer can sleep, and its clock and its zone can change.
    pub ask_again_in: Option<Duration>,
}

/// Says how to call a moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Words {
    /// Less than a minute ago.
    JustNow,
    /// So many minutes ago, from 1 to 59.
    MinutesAgo(u64),
    /// Today, at this time.
    Today(String),
    /// Yesterday, at this time.
    Yesterday(String),
    /// On this day. It has its year when that is another one than now.
    Day(String),
}
