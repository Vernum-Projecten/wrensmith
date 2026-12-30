// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the real panel in a window without a screen, with real programs in it.
//!
//! What stands in the terminal is read the way a screen reader gets it.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a part of a test that fails has to fail the test"
)]

mod keys;
mod life;
mod reading;
mod support;
mod using;
