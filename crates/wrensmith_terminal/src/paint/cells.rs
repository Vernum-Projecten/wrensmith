// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Bounds, Font, Pixels, Point, Size, Window, font, point, size};
use wrensmith_process::TerminalSize;

use crate::screen::Place;

/// Says where the cells of the terminal are on the window.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cells {
    pub(crate) origin: Point<Pixels>,
    pub(crate) size: Size<Pixels>,
    pub(crate) columns: usize,
    pub(crate) lines: usize,
    pub(crate) font: Font,
    pub(crate) font_size: Pixels,
    pub(crate) scale: f32,
}

impl Cells {
    /// Fits as many cells as possible in these bounds.
    pub(crate) fn fit(bounds: Bounds<Pixels>, window: &Window, cx: &App) -> Self {
        let theme = cx.theme();
        let font = font(theme.mono_font_family.clone());
        let font_size = theme.mono_font_size;
        let text = window.text_system();
        let id = text.resolve_font(&font);
        let scale = window.scale_factor();
        let one = Pixels::from(1.);
        let width = text
            .advance(id, font_size, 'm')
            .map_or(font_size, |advance| advance.width)
            .max(one);
        // Whole pixels of the screen, so that no line of the background shows between two rows.
        let height = text.ascent(id, font_size) + text.descent(id, font_size).abs();
        let height = Pixels::from((f32::from(height) * scale).ceil() / scale).max(one);
        Self {
            origin: bounds.origin,
            size: size(width, height),
            columns: whole(bounds.size.width / width).max(2),
            lines: whole(bounds.size.height / height).max(1),
            font,
            font_size,
            scale,
        }
    }

    /// Returns the size for the program.
    pub(crate) fn terminal(&self) -> TerminalSize {
        let count = |count: usize| u16::try_from(count).unwrap_or(u16::MAX);
        let pixels = |length: Pixels, times: usize| {
            count(whole(f32::from(length) * self.scale * many(times)))
        };
        TerminalSize {
            columns: count(self.columns),
            lines: count(self.lines),
            width: pixels(self.size.width, self.columns),
            height: pixels(self.size.height, self.lines),
        }
    }

    /// Returns the place under a point, and whether the point is in its right half. A point outside
    /// belongs to the nearest place.
    pub(crate) fn at(&self, at: Point<Pixels>) -> (Place, bool) {
        let across = (at.x - self.origin.x).max(Pixels::ZERO) / self.size.width;
        let down = (at.y - self.origin.y).max(Pixels::ZERO) / self.size.height;
        let column = whole(across);
        let last = self.columns.saturating_sub(1);
        let place = Place {
            line: whole(down).min(self.lines.saturating_sub(1)),
            column: column.min(last),
        };
        (place, column > last || across.fract() >= 0.5)
    }

    /// Returns where so many cells are, from this place on.
    pub(crate) fn bounds(&self, place: Place, count: usize) -> Bounds<Pixels> {
        Bounds::new(
            self.corner(place),
            size(self.size.width * many(count), self.size.height),
        )
    }

    pub(crate) fn corner(&self, place: Place) -> Point<Pixels> {
        self.origin
            + point(
                self.size.width * many(place.column),
                self.size.height * many(place.line),
            )
    }
}

/// Returns a count for reckoning with lengths. No screen has so many cells that it loses any.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "the standard library has no other way to it"
)]
pub(crate) fn many(count: usize) -> f32 {
    count as f32
}

/// Returns how many whole ones are in a length.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it cuts on purpose, and the largest number stands for everything above it"
)]
pub(crate) fn whole(length: f32) -> usize {
    length.max(0.) as usize
}
