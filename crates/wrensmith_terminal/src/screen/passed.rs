// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::term::{Term, TermMode};

use super::replies::Listener;

/// Is where the cursor stands: the line, the column, and whether the next sign begins a new line.
#[derive(Clone, Copy)]
pub(super) struct Stand {
    line: i32,
    in_line: (usize, bool),
}

/// Counts the lines that left the screen at its top since the start.
///
/// The lines that are kept above the screen do not tell that. Their number stops growing when there
/// is no room for more, and the other screen keeps none.
#[derive(Debug, Default)]
pub(super) struct Passed {
    first: usize,
    other: usize,
    /// The part of the screen that scrolls begins below the first line.
    pub(super) is_below: bool,
    /// The line behind the part that scrolls, when it is not the whole screen.
    end: Option<usize>,
    /// How often the program cleared the whole screen.
    pub(super) cleared: usize,
    /// How many lines were above the first screen when the other one took its place.
    above: usize,
}

impl Passed {
    pub(super) fn stand(term: &Term<Listener>) -> Stand {
        let cursor = &term.grid().cursor;
        Stand {
            line: cursor.point.line.0,
            in_line: (cursor.point.column.0, cursor.input_needs_wrap),
        }
    }

    /// Returns the number of the first line on the screen of the program.
    pub(super) fn count(&self, term: &Term<Listener>) -> usize {
        if term.mode().contains(TermMode::ALT_SCREEN) {
            self.other
        } else {
            self.first
        }
    }

    pub(super) const fn scrolls(&mut self, top: usize, bottom: Option<usize>) {
        self.is_below = top > 1;
        self.end = bottom;
    }

    /// Hears that the whole screen scrolls again.
    pub(super) const fn scrolls_whole(&mut self) {
        self.is_below = false;
        self.end = None;
    }

    /// Hears that a sign was written. In the last line, a new line makes all others move up.
    #[inline]
    pub(super) fn wrote(&mut self, term: &Term<Listener>, before: Stand) {
        let now = Self::stand(term);
        if now.line == before.line && now.in_line < before.in_line {
            self.goes_on(term, before);
        }
    }

    /// Hears that a new line began below this place.
    #[inline]
    pub(super) fn goes_on(&mut self, term: &Term<Listener>, before: Stand) {
        let last = i32::try_from(self.end(term)).unwrap_or(i32::MAX);
        if before.line.saturating_add(1) == last {
            self.moves(term, 1);
        }
    }

    /// Hears that so many lines moved out of the part that scrolls.
    pub(super) fn moves(&mut self, term: &Term<Listener>, lines: usize) {
        if self.is_below {
            return;
        }
        let lines = lines.min(self.end(term));
        let count = if term.mode().contains(TermMode::ALT_SCREEN) {
            &mut self.other
        } else {
            &mut self.first
        };
        *count = count.saturating_add(lines);
    }

    /// Does what can bring the first screen or the other one.
    ///
    /// The window can get another size while the other one is there, and then lines move out of the first one or back.
    pub(super) fn changes(
        &mut self,
        term: &mut Term<Listener>,
        act: impl FnOnce(&mut Term<Listener>),
    ) {
        let is_other = |term: &Term<Listener>| term.mode().contains(TermMode::ALT_SCREEN);
        let (was_other, above) = (is_other(term), term.grid().history_size());
        act(term);
        match (was_other, is_other(term)) {
            (false, true) => self.above = above,
            (true, false) => self.resized(self.above, term.grid().history_size()),
            _ => {}
        }
    }

    /// Hears how many lines were above the first screen before it got another size, and are now.
    pub(super) const fn resized(&mut self, before: usize, now: usize) {
        self.first = self.first.saturating_add(now).saturating_sub(before);
    }

    fn end(&self, term: &Term<Listener>) -> usize {
        let lines = term.screen_lines();
        self.end.map_or(lines, |end| end.min(lines))
    }
}
