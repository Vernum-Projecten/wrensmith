// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the public side of `wrensmith_project`.

#![expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]

mod paths;
