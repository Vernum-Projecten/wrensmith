// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionRange, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{TermMode, viewport_to_point};
use alacritty_terminal::vi_mode::ViMotion;

use super::{Place, Screen, mend};

/// Says how much one press selects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Sign,
    Word,
    Line,
    /// The same columns of several lines.
    Columns,
}

/// Is a step of somebody who selects with the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Motion {
    Up,
    Down,
    Left,
    Right,
    WordLeft,
    WordRight,
    PageUp,
    PageDown,
    LineStart,
    LineEnd,
    Top,
    Bottom,
}

impl Screen {
    /// Begins a selection at the left or right half of a place.
    pub(crate) fn select(&mut self, unit: Unit, place: Place, right: bool) {
        let kind = match unit {
            Unit::Sign => SelectionType::Simple,
            Unit::Word => SelectionType::Semantic,
            Unit::Line => SelectionType::Lines,
            Unit::Columns => SelectionType::Block,
        };
        let point = self.point(place);
        self.term.selection = Some(Selection::new(kind, point, side(right)));
    }

    /// Lets the selection end here.
    pub(crate) fn select_to(&mut self, place: Place, right: bool) {
        let point = self.point(place);
        if let Some(selection) = &mut self.term.selection {
            selection.update(point, side(right));
        }
    }

    pub(crate) fn select_all(&mut self) {
        let start = Point::new(self.term.topmost_line(), Column(0));
        let end = Point::new(self.term.bottommost_line(), self.term.last_column());
        let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);
        selection.update(end, Side::Right);
        self.term.selection = Some(selection);
    }

    pub(crate) fn select_nothing(&mut self) {
        self.term.selection = None;
    }

    /// Returns the text that is selected.
    pub(crate) fn selected(&mut self) -> Option<String> {
        mend::the_last_line(&mut self.term);
        let selection = self.term.selection.as_ref()?;
        let SelectionRange {
            start,
            end,
            is_block,
        } = selection.to_range(&self.term)?;
        // Columns between the two halves of the last one hold nothing, and begin behind it.
        if start.column > self.term.last_column() {
            return None;
        }
        let text = if is_block {
            let lines = (start.line.0..=end.line.0).map(|line| {
                let at = |column| Point::new(Line(line), column);
                let text = self.text(at(start.column), at(end.column));
                text.trim_end().to_owned()
            });
            lines.collect::<Vec<_>>().join("\n")
        } else if selection.ty == SelectionType::Lines {
            self.text(start, end) + "\n"
        } else {
            self.text(start, end)
        };
        (!text.is_empty()).then_some(text)
    }

    /// Returns the text between two places.
    fn text(&self, start: Point, mut end: Point) -> String {
        // A wide sign without room begins on the next line, and leaves an empty cell here.
        // `alacritty_terminal` 0.26.0 would add a sign of the line before it.
        let last = &self.term.grid()[end];
        if last.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER) {
            if end == start {
                return String::new();
            }
            end.column = Column(end.column.0.saturating_sub(1));
        }
        self.term.bounds_to_string(start, end)
    }

    /// Begins or ends selecting with the keyboard.
    pub(crate) fn mark(&mut self, on: bool) {
        if self.is_marking() != on {
            self.term.selection = None;
            self.term.toggle_vi_mode();
        }
    }

    pub(super) fn is_marking(&self) -> bool {
        self.term.mode().contains(TermMode::VI)
    }

    /// Moves the place where the keyboard selects, and takes the selection along or drops it.
    pub(crate) fn mark_to(&mut self, motion: Motion, extends: bool) {
        if !self.is_marking() {
            return;
        }
        mend::the_last_line(&mut self.term);
        let begun = self.term.vi_mode_cursor.point;
        if !extends {
            self.term.selection = None;
        } else if self.term.selection.is_none() {
            let selection = Selection::new(SelectionType::Simple, begun, Side::Left);
            self.term.selection = Some(selection);
        }
        let lines = self.term.screen_lines();
        let grid = self.term.grid();
        let column = Column(begun.column.0);
        match motion {
            Motion::Up => self.term.vi_motion(ViMotion::Up),
            Motion::Down => self.term.vi_motion(ViMotion::Down),
            Motion::Left => self.term.vi_motion(ViMotion::Left),
            Motion::Right => self.term.vi_motion(ViMotion::Right),
            Motion::WordLeft => self.term.vi_motion(ViMotion::SemanticLeft),
            Motion::WordRight => self.term.vi_motion(ViMotion::SemanticRight),
            Motion::LineStart => self.term.vi_motion(ViMotion::First),
            Motion::LineEnd => self.term.vi_motion(ViMotion::Last),
            Motion::PageUp => {
                let line = (begun.line - lines).max(grid.topmost_line());
                self.term.vi_goto_point(Point::new(line, column));
            }
            Motion::PageDown => {
                let line = (begun.line + lines).min(grid.bottommost_line());
                self.term.vi_goto_point(Point::new(line, column));
            }
            Motion::Top => {
                let line = grid.topmost_line();
                self.term.vi_goto_point(Point::new(line, Column(0)));
            }
            Motion::Bottom => {
                let point = Point::new(grid.bottommost_line(), grid.last_column());
                self.term.vi_goto_point(point);
            }
        }
        let point = self.term.vi_mode_cursor.point;
        if let Some(selection) = &mut self.term.selection {
            selection.update(point, Side::Left);
            selection.include_all();
        }
    }

    fn point(&self, place: Place) -> Point {
        let line = place.line.min(self.term.screen_lines().saturating_sub(1));
        let column = Column(place.column).min(self.term.last_column());
        viewport_to_point(self.term.grid().display_offset(), Point::new(line, column))
    }
}

fn side(right: bool) -> Side {
    if right {
        Direction::Right
    } else {
        Direction::Left
    }
}
