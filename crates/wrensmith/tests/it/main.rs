// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Tests of the app through its windows.

mod about;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod after_update;
mod another_folder;
mod assets;
mod commit;
#[path = "../../examples/pictures/desk.rs"]
mod desk;
mod direction;
mod disks;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod drawn;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod edges;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a helper of a test may fail the test"
)]
mod focus;
#[path = "../../examples/pictures/gallery/mod.rs"]
mod gallery;
mod language;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod library;
mod main_window;
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a helper of a test may fail the test"
)]
mod menu_row;
mod menus;
mod number;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod painted;
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a helper of a test may fail the test"
)]
mod person;
mod playing;
mod project_menu;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod project_settings;
mod projects;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod questions;
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a helper of a test may fail the test"
)]
mod reasons;
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a helper of a test may fail the test"
)]
mod scenes;
#[path = "../../examples/pictures/stand_in.rs"]
mod stand_in;
mod theme;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a helper of a test may fail the test"
)]
mod translations;
mod troubles;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a helper of a test may fail the test"
)]
mod updates;
#[cfg(windows)]
mod windows_icon;
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
mod work;
