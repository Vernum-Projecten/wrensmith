// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pictures of the view, on a connection of their own.
//!
//! Neither side waits for the other. The engine offers a picture and goes on, and a thread
//! sends the newest one it has. In the app a thread reads every picture that comes, and keeps
//! the newest until someone takes it.
//!
//! Each picture says its own size, so a view that changes needs no agreement. The system
//! throws away what was on its way when a process dies.

mod header;
mod receive;
mod send;
#[cfg(test)]
mod tests;

pub use header::PixelFormat;
pub use receive::Picture;
pub(crate) use receive::receive;
pub use send::{Drawing, DrawingError};
pub(crate) use send::{Numbered, send};
