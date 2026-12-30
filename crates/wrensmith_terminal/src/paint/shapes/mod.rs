// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Signs that are parts of a picture and have to touch the next cell. A font leaves a thin line
//! between them, so this crate draws them itself.
//!
//! - `blocks`: bars, shades and quarters
//! - `boxes`: lines, corners and crossings

mod blocks;
mod boxes;

use gpui_kit::{Bounds, Hsla, Pixels, Window, point, size};

/// Says whether this module draws the sign, so that the font does not.
pub(super) fn draws(sign: char) -> bool {
    matches!(sign, '\u{2500}'..='\u{259f}')
}

/// Draws a sign in its cell. `ground` is the color behind it, and `scale` how many pixels of the
/// screen one pixel has.
pub(super) fn paint(
    sign: char,
    cell: Bounds<Pixels>,
    ink: Hsla,
    ground: Hsla,
    scale: f32,
    window: &mut Window,
) {
    if sign < '\u{2580}' {
        boxes::paint(sign, cell, ink, ground, scale, window);
    } else {
        blocks::paint(sign, cell, ink, window);
    }
}

/// Returns a line of this height somewhere in a cell, over its whole width.
pub(super) fn stripe(cell: Bounds<Pixels>, top: Pixels, height: Pixels) -> Bounds<Pixels> {
    Bounds::new(
        cell.origin + point(Pixels::ZERO, top),
        size(cell.size.width, height),
    )
}
