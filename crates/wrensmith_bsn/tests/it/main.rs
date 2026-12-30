// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the public side of `wrensmith_bsn`.

#![expect(
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::unwrap_used,
    reason = "a helper of a test fails it, and a test uses `?` for its setup"
)]

mod bevy_bsn;
mod corpus;
mod differences;
mod hostile;
mod judge;
mod soup;
