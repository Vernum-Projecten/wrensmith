// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Making a commit from what the person chose.
//!
//! - `beside`: a commit of the person while another one is copied
//! - `chosen`: checks the choice against the present state, and says what the index has to hold
//! - `log`: whether our commit is there, and which one came before it
//! - `make`: the commit itself
//! - `marks`: whether a commit would have the marks of a conflict
//! - `person`: who makes it

mod beside;
mod chosen;
mod log;
mod make;
mod marks;
mod person;
mod proposed;

pub(crate) use chosen::{check, whole};
pub(crate) use log::commits_of_the_app;
pub(crate) use make::as_paths;
pub use make::{Committed, LastCommit, NewCommit};
pub use person::Person;
