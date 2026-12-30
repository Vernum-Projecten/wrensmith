// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of `wrensmith_link` between two real processes, one of which dies or hangs.

#![expect(
    clippy::expect_used,
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod crashes;
mod pictures;
mod questions;
mod stand_in;

use std::time::Duration;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// Much longer than anything here takes, so a slow computer does not fail the tests.
const LONG: Duration = Duration::from_secs(60);
