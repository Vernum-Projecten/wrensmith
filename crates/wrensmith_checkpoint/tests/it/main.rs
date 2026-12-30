// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Recording a project and bringing it back (CHK-1, CHK-2 and CHK-3).
//!
//! - `support`: a project in a folder of its own, and everything that is in it
//! - `record`: what a checkpoint has, and what it leaves out
//! - `restore`: how files come back, and what stays
//! - `git`: the user's own repository stays as it is, and nothing of a project runs (CHK-4)
//! - `rules`: the same files as the real Git ignores
//! - `stopped`: a restore that ends in the middle
//! - `random`: random changes and random moments to stop
//! - `store`: moved projects, several sessions, and cleaning up
//! - `size`: a large project, which runs only when asked

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test may fail with an assertion or with an error"
)]

mod git;
mod random;
mod record;
mod restore;
mod rules;
mod size;
mod stopped;
mod store;
mod support;
