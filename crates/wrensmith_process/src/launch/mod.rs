// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starts one process and reads what it writes.
//!
//! This is the only place in Wrensmith that starts a program. Everything above it goes through
//! [`Programs`](crate::Programs).
//!
//! - `spawn`: a start with the means to end the program again
//! - `start`: the start itself, for each system
//! - `life`: waits for the process and ends it
//! - `app`: where the program file of the app is
//! - `channel`: input and output
//! - `kept`: output that is kept, up to a limit
//! - `text`: puts characters together that arrive in pieces

mod app;
mod channel;
mod kept;
mod life;
#[cfg(unix)]
mod patience;
mod spawn;
mod start;
mod text;

#[cfg(unix)]
pub(crate) use app::AppProblem;
pub(crate) use app::{App, START_LIMIT};
pub(crate) use channel::Channel;
pub use channel::{Input, Output, Pipe, PipeWriter};
pub use kept::{Kept, KeptText};
pub use life::EndError;
#[cfg(unix)]
use life::collect;
pub(crate) use life::{Life, Stage};
#[cfg(unix)]
pub(crate) use spawn::spawn_in_terminal;
#[cfg(all(test, unix))]
pub(crate) use spawn::testing;
pub(crate) use spawn::{Blueprint, Started, spawn};
#[cfg(unix)]
pub(crate) use start::become_program;
