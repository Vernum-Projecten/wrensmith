// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::Rgb;
use gpui_kit::{Bounds, Pixels, UnderlineStyle, Window, fill, point};

use super::cells::Cells;
use super::shapes::stripe;
use crate::look;
use crate::screen::{Place, Row, Shown};

/// Draws the lines under and through the text of a row. `marked` has the places of the link under
/// the mouse.
pub(super) fn paint(row: &Row, line: usize, marked: &[Place], cells: &Cells, window: &mut Window) {
    let kind = |column: usize, cell: &Shown| {
        let is_marked = marked.contains(&Place { line, column });
        let under = cell.underline.or(is_marked.then_some(cell.ink));
        let through = cell.flags.contains(Flags::STRIKEOUT).then_some(cell.ink);
        (under, through, cell.flags & Flags::ALL_UNDERLINES)
    };
    let mut start = 0;
    while let Some(first) = row.cells.get(start) {
        let wanted = kind(start, first);
        let count = row
            .cells
            .iter()
            .enumerate()
            .skip(start)
            .take_while(|(column, cell)| kind(*column, cell) == wanted)
            .count()
            .max(1);
        let bounds = cells.bounds(
            Place {
                line,
                column: start,
            },
            count,
        );
        let (under, through, flags) = wanted;
        if let Some(color) = under {
            paint_under(bounds, color, flags, cells, window);
        }
        if let Some(color) = through {
            let top = cells.size.height * 0.55;
            window.paint_quad(fill(
                stripe(bounds, top, thickness(cells)),
                look::shown(color),
            ));
        }
        start = start.saturating_add(count);
    }
}

/// Returns one pixel of the size of the text, and never less than one of the screen.
fn thickness(cells: &Cells) -> Pixels {
    Pixels::from(1.).max(cells.font_size / 14.)
}

fn paint_under(
    bounds: Bounds<Pixels>,
    color: Rgb,
    flags: Flags,
    cells: &Cells,
    window: &mut Window,
) {
    let color = look::shown(color);
    let thick = thickness(cells);
    let top = cells.size.height - thick * 2.;
    if flags.contains(Flags::UNDERCURL) {
        let style = UnderlineStyle {
            thickness: thick,
            color: Some(color),
            wavy: true,
        };
        let from = bounds.origin + point(Pixels::ZERO, cells.size.height - thick * 3.);
        window.paint_underline(from, bounds.size.width, &style);
        return;
    }
    let (dash, gap) = if flags.contains(Flags::DOTTED_UNDERLINE) {
        (thick, thick)
    } else if flags.contains(Flags::DASHED_UNDERLINE) {
        (cells.size.width / 2., cells.size.width / 2.)
    } else {
        (bounds.size.width, Pixels::ZERO)
    };
    let mut left = Pixels::ZERO;
    while left < bounds.size.width {
        let mut part = stripe(bounds, top, thick);
        part.origin.x += left;
        part.size.width = dash.min(bounds.size.width - left);
        window.paint_quad(fill(part, color));
        left += dash + gap;
    }
    if flags.contains(Flags::DOUBLE_UNDERLINE) {
        let above = stripe(bounds, top - thick * 2., thick);
        window.paint_quad(fill(above, color));
    }
}
