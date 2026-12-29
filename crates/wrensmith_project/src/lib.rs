// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Project folders and safe paths inside them.
//!
//! Everything that reads or writes a file of the user's project starts here. A
//! [`ProjectPath`] cannot point outside its project.

mod path;

pub use path::{PathError, ProjectPath, ProjectRoot};
