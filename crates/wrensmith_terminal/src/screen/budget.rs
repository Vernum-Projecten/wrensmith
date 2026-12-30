// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::Hyperlink;
use unicode_width::UnicodeWidthChar as _;

use super::replies::Listener;

/// How many cells the lines above the screen have together. A cell takes 24 bytes, so this is
/// 60 MB.
const CELLS: usize = 2_500_000;
/// How many lines are kept above the screen when they are not very wide.
const LINES: usize = 10_000;
/// How many bytes the marks and links of all cells may take.
const EXTRAS: usize = 32 * 1024 * 1024;
/// How many marks a sign can have. The longest sign that a language needs has fewer.
/// <https://www.unicode.org/reports/tr15/#Stream_Safe_Text_Format>
const MARKS: usize = 30;
/// About what one cell takes for its first mark or its link, without their text.
const FIRST: usize = 128;

/// Returns how many lines are kept above a screen with so many columns.
pub(super) fn lines_above(columns: usize) -> usize {
    CELLS.checked_div(columns).unwrap_or(LINES).min(LINES)
}

/// Limits what a program can make the app keep.
///
/// The lines have a limit of their own. This one is for what a cell has beside its sign.
#[derive(Default)]
pub(super) struct Budget {
    used: usize,
}

impl Budget {
    /// Counts a mark, and says whether the cell has room for it. Other signs always have room.
    #[inline]
    pub(super) fn takes(&mut self, term: &mut Term<Listener>, sign: char) -> bool {
        // No mark comes before these.
        if sign < '\u{a0}' || sign.width() != Some(0) {
            return true;
        }
        let count = under_the_mark(term).zerowidth().map_or(0, <[char]>::len);
        if count >= MARKS {
            return false;
        }
        self.add(term, if count == 0 { FIRST } else { size_of::<char>() });
        true
    }

    /// Counts a link.
    pub(super) fn link(&mut self, term: &mut Term<Listener>, link: &Hyperlink) {
        let id = link.id.as_ref().map_or(0, String::len);
        self.add(
            term,
            FIRST.saturating_add(link.uri.len()).saturating_add(id),
        );
    }

    fn add(&mut self, term: &mut Term<Listener>, bytes: usize) {
        self.used = self.used.saturating_add(bytes);
        if self.used > EXTRAS {
            self.sweep(term);
        }
    }

    /// Counts again what is really there, and takes it from the oldest lines when it is too much.
    #[cold]
    fn sweep(&mut self, term: &mut Term<Listener>) {
        self.used = 0;
        let (top, bottom) = (term.topmost_line().0, term.bottommost_line().0);
        let grid = term.grid_mut();
        // The newest lines are the ones that a person still looks at.
        for line in (top..=bottom).rev() {
            for cell in &mut grid[Line(line)] {
                let size = size(cell);
                if self.used.saturating_add(size) > EXTRAS >> 1 {
                    cell.extra = None;
                } else {
                    self.used = self.used.saturating_add(size);
                }
            }
        }
    }
}

/// Returns the cell that gets a mark now.
fn under_the_mark(term: &Term<Listener>) -> &Cell {
    let grid = term.grid();
    let Point { line, mut column } = grid.cursor.point;
    let back = |column: Column| Column(column.0.saturating_sub(1));
    if !grid.cursor.input_needs_wrap {
        column = back(column);
    }
    if grid[line][column].flags.contains(Flags::WIDE_CHAR_SPACER) {
        column = back(column);
    }
    &grid[line][column]
}

fn size(cell: &Cell) -> usize {
    if cell.extra.is_none() {
        return 0;
    }
    let marks = cell.zerowidth().map_or(0, size_of_val);
    let link = cell
        .hyperlink()
        .map_or(0, |link| link.uri().len().saturating_add(link.id().len()));
    FIRST.saturating_add(marks).saturating_add(link)
}
