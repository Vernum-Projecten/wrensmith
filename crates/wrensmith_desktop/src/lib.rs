// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the Wrensmith app needs as a program on a desktop, without its interface.
//!
//! An app uses the parts in this order when it starts:
//!
//! 1. [`start`] finds out whether the app runs already, and hands over what to open.
//! 2. [`run::Run`] marks that this run began, and tells which earlier ones ended badly.
//! 3. [`logs::Logs`] writes events of our own code, and where a library failed, to files with a size
//!    limit.
//! 4. [`crash::CrashReports`] writes a file when our code panics.
//!
//! While it runs, [`look`] says how the system wants an app to look, and [`move_to_trash`] takes a file away.
//!
//! Everything stays on the computer. Nothing here sends anything.
//!
//! # What may never be logged
//!
//! Keys and passwords, prompts and answers of an AI tool, contents of files, contents of a
//! terminal, and environment variables. Log names, numbers and states. An error of the
//! system is fine. A text that came from a file, a program or a person is not.

mod about;
mod clock;
pub mod crash;
mod home;
pub mod logs;
pub mod look;
pub mod run;
pub mod start;
mod trash;

pub use about::About;
pub use clock::Clock;
pub use trash::{DeletedForGood, move_to_trash};
