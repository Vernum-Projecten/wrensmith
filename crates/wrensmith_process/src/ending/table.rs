// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use serde::{Deserialize, Serialize};

/// Tells one process from every other one.
///
/// The system gives the number of a process that ended to a new one. The moment at which a
/// process started tells the two apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Mark {
    pub(crate) id: u32,
    /// In steps of the clock since the computer started on Linux, in seconds on macOS.
    pub(crate) started: u64,
}

/// Is one living process. One that ended and only waits for its parent is not in the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) mark: Mark,
    pub(crate) parent: u32,
    pub(crate) session: u32,
}

#[cfg(target_os = "linux")]
pub(crate) use super::linux::{all, boot, one};
#[cfg(target_os = "macos")]
pub(crate) use super::macos::{all, boot, one};
