// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Ends programs with everything that they started, and nothing else.
//!
//! - `ended`: how a program ended
//! - `kin`: which processes belong to a program, on macOS and Linux
//! - `table`: all processes of the computer, on macOS and Linux
//! - `linux`, `macos`: how the table is read
//! - `job`: the job object of Windows

mod ended;
#[cfg(windows)]
mod job;
#[cfg(unix)]
mod kin;
#[cfg(any(target_os = "linux", all(unix, test)))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(unix)]
mod table;

pub use ended::Ended;
#[cfg(windows)]
pub(crate) use job::{AdoptingJob, Group};
#[cfg(unix)]
pub(crate) use kin::{Force, Kin};
#[cfg(unix)]
pub(crate) use table::{Mark, boot, one, since};
