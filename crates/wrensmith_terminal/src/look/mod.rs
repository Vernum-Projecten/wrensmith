// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colors of the terminal, which follow the theme of the app and can always be read.
//!
//! - `contrast`: how well two colors can be told apart, and a color that is far enough away
//! - `palette`: the colors that a program can name
//! - `theme`: makes the palette from the theme

pub(crate) mod contrast;
mod palette;
mod theme;

pub(crate) use palette::Palette;
#[cfg(test)]
pub(crate) use palette::for_tests;
pub(crate) use theme::{of_the_theme, shown};
