// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The calls to Windows that our other crates need.
//!
//! This is the only crate of ours that calls Windows itself, and the only one with `unsafe` code (ADR 0044). Each module has the
//! calls for one thing. It is empty on macOS and Linux.
//!
//! - `console`: programs hear Ctrl+C again
//! - `job`: a group of programs that ends with this one
//! - `look`: the contrast, the text size, and light or dark
//! - `regional`: how the person writes a day and a time
//! - `start`: a program that is in such a group from its first moment
//! - `trash`: a file goes to the Recycle Bin

#[cfg(windows)]
mod console;
#[cfg(windows)]
mod job;
#[cfg(windows)]
mod look;
#[cfg(windows)]
mod regional;
#[cfg(windows)]
mod start;
#[cfg(windows)]
mod trash;

#[cfg(windows)]
pub use console::hear_control_c;
#[cfg(windows)]
pub use job::Job;
#[cfg(windows)]
pub use look::{ContrastColours, WindowsLook, WindowsLookChanges, windows_look};
#[cfg(windows)]
pub use regional::{Regional, regional};
#[cfg(windows)]
pub use start::{Files, Request, Started, start};
#[cfg(windows)]
pub use trash::{Went, move_to_trash};
