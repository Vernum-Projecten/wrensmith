// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the app through its windows.

mod about;
mod direction;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod drawn;
#[path = "../../examples/pictures/gallery/mod.rs"]
mod gallery;
mod language;
mod main_window;
mod menus;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod painted;
mod theme;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a helper of a test may fail the test"
)]
mod translations;
#[cfg(windows)]
mod windows_icon;
