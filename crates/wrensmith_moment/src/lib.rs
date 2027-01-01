// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Writes a day and a time as the person knows them.
//!
//! - [`Wishes`] are what the system knows about the person: the region, the clock and the calendar
//! - [`Writer`] writes days and moments in one language, with these wishes
//! - [`When`] is a moment as somebody says it, such as "5 minutes ago"
//!
//! The words around a time, such as "Today at", belong to the texts of the app.

mod when;
mod wishes;
mod writer;

pub use when::{When, Words};
pub use wishes::Wishes;
pub use writer::Writer;
