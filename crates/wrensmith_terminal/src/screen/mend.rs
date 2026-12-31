// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps the lines whole. A program can take away half of what belongs together, and
//! `alacritty_terminal` 0.26.0 then looks for the other half before the first column or below the
//! last line, or searches without an end.

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::Line;
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::Flags;

use super::replies::Listener;

/// Turns each half of a wide sign that lost the other one into an empty cell.
///
/// The cell that stays empty before a wide sign without room is always the last one.
pub(super) fn wide_signs(term: &mut Term<Listener>, line: Line) {
    let mut rest = &mut term.grid_mut()[line][..];
    if let Some(cell) = rest.first_mut() {
        cell.flags.remove(Flags::WIDE_CHAR_SPACER);
    }
    while let Some((cell, after)) = rest.split_first_mut() {
        if let Some(next) = after.first_mut() {
            cell.flags.remove(Flags::LEADING_WIDE_CHAR_SPACER);
            if !cell.flags.contains(Flags::WIDE_CHAR) {
                next.flags.remove(Flags::WIDE_CHAR_SPACER);
            } else if !next.flags.contains(Flags::WIDE_CHAR_SPACER) {
                cell.clear_wide();
            }
        } else if cell.flags.contains(Flags::WIDE_CHAR) {
            cell.clear_wide();
        }
        rest = after;
    }
}

/// Takes the mark from the last line that it goes on in the next one. That one can be pushed away.
///
/// Another width of the window can leave the mark in the middle of a line too.
pub(super) fn the_last_line(term: &mut Term<Listener>) {
    let line = term.bottommost_line();
    for cell in &mut term.grid_mut()[line][..] {
        cell.flags
            .remove(Flags::LEADING_WIDE_CHAR_SPACER | Flags::WRAPLINE);
    }
}

/// Puts the place of the keyboard back into a line that is still there.
///
/// Another screen or an empty history takes lines away, and the place stays where it was.
pub(super) fn the_keyboard(term: &mut Term<Listener>) {
    let (first, last) = (term.topmost_line(), term.bottommost_line());
    let line = &mut term.vi_mode_cursor.point.line;
    *line = (*line).clamp(first, last);
}
