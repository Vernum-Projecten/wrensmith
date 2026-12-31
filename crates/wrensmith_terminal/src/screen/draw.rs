// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::sync::Arc;
use std::time::Instant;

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::selection::SelectionRange;
use alacritty_terminal::term::cell::{Cell, Flags, Hyperlink};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::point_to_viewport;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};
use wrensmith_ui_open::Address;

use super::frame::{Cursor, Frame, Place, Row, Shown};
use super::{COUNT_AGAIN, Screen, mend};
use crate::look::{Palette, contrast};

impl Screen {
    /// Makes a picture of what the person sees now.
    pub(crate) fn frame(&mut self) -> Frame {
        mend::the_last_line(&mut self.term);
        let found = self.look_again();
        let content = self.term.renderable_content();
        let mut painter = Painter {
            palette: &self.palette,
            changed: content.colors,
            selection: content.selection,
            seen: &found,
            links: Links::default(),
            last: None,
        };
        let grid = self.term.grid();
        let offset = grid.display_offset();
        let top = i32::try_from(offset).unwrap_or(i32::MAX).saturating_neg();
        let rows = (0..grid.screen_lines())
            .map(|line| {
                let line = Line(top) + line;
                let cells = &grid[line];
                Row {
                    cells: (0..grid.columns())
                        .map(|column| {
                            let column = Column(column);
                            painter.shown(Point::new(line, column), &cells[column])
                        })
                        .collect(),
                    goes_on: cells[grid.last_column()].flags.contains(Flags::WRAPLINE),
                }
            })
            .collect();
        let ground = painter.ground();
        let cursor = (content.cursor.shape != CursorShape::Hidden)
            .then(|| point_to_viewport(offset, content.cursor.point))
            .flatten()
            .filter(|point| point.line < grid.screen_lines())
            .map(|point| {
                let color = self.palette.numbered(258, content.colors);
                let color = contrast::readable(color, ground, LEAST_FOR_A_SHAPE);
                Cursor {
                    place: Place {
                        line: point.line,
                        column: point.column.0,
                    },
                    shape: content.cursor.shape,
                    blinks: self.term.cursor_style().blinking,
                    color,
                    ink: contrast::readable(ground, color, self.palette.least_contrast),
                }
            });
        Frame {
            rows,
            cursor,
            is_line_full: grid.cursor.input_needs_wrap,
            links: painter.links.addresses,
            ground,
            modes: self.modes(),
            above: grid.history_size().saturating_sub(offset),
            below: offset,
            passed: self.passed.count(&self.term),
            cleared: self.passed.cleared,
            has_selection: content.selection.is_some(),
            is_marking: self.is_marking(),
            found: self.search.as_ref().map(super::Search::found),
        }
    }

    /// Returns the places on the screen that a search finds, and counts all of them now and then.
    fn look_again(&mut self) -> Vec<Match> {
        let Some(search) = &mut self.search else {
            return Vec::new();
        };
        if self
            .counted
            .is_none_or(|counted| counted.elapsed() >= COUNT_AGAIN)
        {
            search.count(&self.term);
            self.counted = Some(Instant::now());
        }
        search.seen(&self.term)
    }
}

/// How well a shape such as the cursor has to stand out.
/// <https://www.w3.org/TR/WCAG22/#non-text-contrast>
const LEAST_FOR_A_SHAPE: f32 = 3.;

/// Finds the color for each place.
struct Painter<'a> {
    palette: &'a Palette,
    changed: &'a Colors,
    selection: Option<SelectionRange>,
    seen: &'a [Match],
    links: Links,
    /// The last pair of colors and the color that can be read, because most cells are alike.
    last: Option<(Rgb, Rgb, Rgb)>,
}

impl Painter<'_> {
    fn ground(&self) -> Rgb {
        self.palette.numbered(257, self.changed)
    }

    fn shown(&mut self, point: Point, cell: &Cell) -> Shown {
        let is = |flags| cell.flags.intersects(flags);
        let mut ink = self
            .palette
            .of(cell.fg, is(Flags::BOLD) && !is(Flags::DIM), self.changed);
        let mut ground = self.palette.of(cell.bg, false, self.changed);
        let mut is_plain = cell.bg == Color::Named(NamedColor::Background);
        if is(Flags::INVERSE) {
            std::mem::swap(&mut ink, &mut ground);
            is_plain = false;
        }
        if is(Flags::DIM) {
            ink = contrast::mix(ink, ground, 6);
        }
        let is_selected = self
            .selection
            .as_ref()
            .is_some_and(|selection| selection.contains(point));
        if is_selected {
            ground = self.palette.selected;
            is_plain = false;
        } else if self.is_found(point) {
            ground = self.palette.found;
            is_plain = false;
        }
        let sign = if cell.c.is_control() { ' ' } else { cell.c };
        let goes_to = cell.hyperlink().and_then(|link| self.links.number(link));
        if !is_drawing(sign) {
            ink = self.readable(ink, ground);
        }
        let underline = (is(Flags::ALL_UNDERLINES) || goes_to.is_some()).then(|| {
            let color = cell
                .underline_color()
                .map_or(ink, |color| self.palette.of(color, false, self.changed));
            contrast::readable(color, ground, LEAST_FOR_A_SHAPE)
        });
        let marks = cell.zerowidth().filter(|marks| !marks.is_empty());
        Shown {
            sign,
            marks: marks.map(|marks| Arc::from(marks.iter().collect::<String>())),
            ink,
            ground: (!is_plain).then_some(ground),
            underline,
            flags: cell.flags,
            link: goes_to,
            is_selected,
        }
    }

    fn is_found(&mut self, point: Point) -> bool {
        // The places come in the order of the screen, and so do the cells.
        while let [first, rest @ ..] = self.seen {
            if *first.end() < point {
                self.seen = rest;
            } else {
                return *first.start() <= point;
            }
        }
        false
    }

    fn readable(&mut self, ink: Rgb, ground: Rgb) -> Rgb {
        if let Some((last_ink, last_ground, readable)) = self.last
            && (last_ink, last_ground) == (ink, ground)
        {
            return readable;
        }
        let readable = contrast::readable(ink, ground, self.palette.least_contrast);
        self.last = Some((ink, ground, readable));
        readable
    }
}

/// Says whether a sign is part of a picture: lines, blocks and the parts of a bar.
///
/// Two of them have to have the same color to look like one shape.
fn is_drawing(sign: char) -> bool {
    matches!(sign, '\u{2500}'..='\u{259f}' | '\u{e0b0}'..='\u{e0d7}' | '\u{1fb00}'..='\u{1fbaf}')
}

/// Holds the links on the screen, each of them once.
#[derive(Default)]
struct Links {
    links: Vec<Hyperlink>,
    addresses: Vec<Address>,
}

impl Links {
    fn number(&mut self, link: Hyperlink) -> Option<usize> {
        // Neighbours have the same one, so the search starts at the end.
        if let Some(number) = self.links.iter().rposition(|known| *known == link) {
            return Some(number);
        }
        let address = Address::new(link.uri())?;
        self.links.push(link);
        self.addresses.push(address);
        self.links.len().checked_sub(1)
    }
}
