// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does, as the bytes that a program expects from a terminal.
//!
//! - `keys`: keys that are no text, and which of them belong to the app
//! - `mouse`: presses, movements and the wheel
//! - `paste`: pasted text, which never runs by itself

mod keys;
mod mouse;
mod paste;

pub(crate) use keys::{Belongs, belongs, bytes_of};
pub(crate) use mouse::{Button, Mouse, Movement, report};
pub(crate) use paste::{Pasted, prepare};
