// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What to start, and who decided it.
//!
//! - `word`: one argument or value, and where it may come from
//! - `program`: which program
//! - `folder`: where it runs
//! - `readable`: paths as every tool on Windows understands them
//! - `start`: all of it together
//! - `trust`: a command of a project, and the proof that the user agreed to it

mod folder;
mod program;
mod readable;
mod start;
#[cfg(test)]
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
mod tests;
mod trust;
mod word;

pub use folder::Folder;
pub use program::Program;
pub(crate) use program::Which;
pub use start::{DecidedBy, Start};
pub use trust::{NotTrusted, ProjectCommand, TrustProof};
pub use word::{RequestError, UserChoice, Word};
