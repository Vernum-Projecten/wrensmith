// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Runs one command of Git at a time for whoever asks, and reads what it says.
//!
//! - `order`: which command, and what goes with it
//! - `runner`: starts it, listens, and ends it when nobody wants it any more
//! - `lines`: takes the progress out of what Git tells the person
//! - `progress`: how far it is
//! - `words`: what is left of it, for the screen
//! - `events`: which hook failed

mod events;
mod lines;
mod order;
mod progress;
mod runner;
mod watch;
mod words;

pub(crate) use order::{Order, SUBMODULES_TOO};
pub use progress::{Progress, Step};
pub(crate) use runner::{Done, Runner};
pub use watch::{News, Watch};
pub use words::Words;
