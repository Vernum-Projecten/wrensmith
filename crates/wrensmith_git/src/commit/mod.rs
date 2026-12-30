// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Making a commit from what the person chose.
//!
//! - `chosen`: checks the choice against the present state, and says what the index has to hold
//! - `log`: whether our commit is there, and which one came before it
//! - `make`: the commit itself
//! - `person`: who makes it

mod chosen;
mod log;
mod make;
mod person;

pub(crate) use chosen::{check, whole, with_marks};
pub(crate) use make::as_paths;
pub use make::{Committed, LastCommit, NewCommit};
pub use person::Person;
