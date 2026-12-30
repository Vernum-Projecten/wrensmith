// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the public side of `wrensmith_build`, with the real Cargo and Git.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod build;
#[cfg(unix)]
mod computer;
mod game;
mod repository;
mod slow;
mod support;
mod this_computer;
