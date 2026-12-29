// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the app through its windows.

mod about;
mod direction;
#[cfg(debug_assertions)]
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod drawn;
mod language;
mod main_window;
mod menus;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a helper of a test may fail the test"
)]
mod translations;
#[cfg(windows)]
mod windows_icon;
