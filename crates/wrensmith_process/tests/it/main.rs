// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the public side of `wrensmith_process`, with real programs.
//!
//! Proves ADR 0032 point 8 and DSK-13.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod app;
mod arguments;
#[cfg(windows)]
mod batch;
mod chosen;
mod ending;
mod environment;
mod git;
mod killed;
mod output;
#[cfg(unix)]
mod shell;
mod support;
mod terminal;
