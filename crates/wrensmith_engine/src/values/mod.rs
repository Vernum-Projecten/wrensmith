// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the types of Bevy and of the game look like, for the inspector of the app.
//!
//! Everything comes from the registry of Bevy, so a part of the game gets the same fields as one of Bevy.

mod describe;
mod limits;
mod tell;
#[cfg(test)]
mod tests;

pub(crate) use describe::describe;
pub(crate) use tell::Teller;
