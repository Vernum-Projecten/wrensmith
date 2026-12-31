// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The calls to Windows that no library offers without `unsafe`.
//!
//! This is the only crate of ours with `unsafe` code, and it holds nothing else (ADR 0044). Each module has the
//! calls for one thing. It is empty on macOS and Linux.
//!
//! - `console`: programs hear Ctrl+C again
//! - `job`: a group of programs that ends with this one
//! - `regional`: how the person writes a day and a time
//! - `start`: a program that is in such a group from its first moment

#[cfg(windows)]
mod console;
#[cfg(windows)]
mod job;
#[cfg(windows)]
mod regional;
#[cfg(windows)]
mod start;

#[cfg(windows)]
pub use console::hear_control_c;
#[cfg(windows)]
pub use job::Job;
#[cfg(windows)]
pub use regional::{Regional, regional};
#[cfg(windows)]
pub use start::{Files, Request, Started, start};
