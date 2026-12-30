// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Getting from a server and giving to it.
//!
//! - `server`: which servers a repository knows, and whether their addresses are safe
//! - `fetch`: getting news, and joining them with the own work
//! - `push`: giving commits to a server
//! - `copy`: getting a whole project from an address

mod copy;
mod fetch;
mod push;
mod server;

pub use copy::{AtAddress, NewCopy};
pub use fetch::{Gone, Join, Pulled};
pub use push::{Force, PushTarget, Pushed};
pub use server::Remote;
