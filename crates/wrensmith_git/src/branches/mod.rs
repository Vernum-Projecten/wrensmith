// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The branches of a repository.
//!
//! - `list`: all of them, with what a list shows
//! - `place`: where to go, and where a new branch starts
//! - `switching`: opening another branch without losing anything
//! - `naming`: making, renaming, deleting and cleaning up
//! - `in_the_way`: files on the disk that Git would write over without a word

mod in_the_way;
mod list;
mod naming;
mod place;
mod switching;

pub use list::{Branch, Branches};
pub use naming::CleanedUp;
pub use place::Place;
pub use switching::WithoutBranch;
