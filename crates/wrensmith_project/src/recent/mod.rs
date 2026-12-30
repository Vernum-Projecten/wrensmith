// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The projects that were opened last, for the first screen, the menus and the jump list.
//!
//! - `file`: the list in `recent.toml`
//! - `place`: whether the folder of a project is there now

mod file;
mod place;

pub use file::{RecentFile, RecentProject};
pub use place::ProjectPlace;
