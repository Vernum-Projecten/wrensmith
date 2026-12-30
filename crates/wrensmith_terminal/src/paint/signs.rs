// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::{
    App, FontStyle, FontWeight, Hsla, Pixels, Point, ShapedLine, SharedString, TextAlign, TextRun,
    Window, point,
};

use alacritty_terminal::term::cell::Flags;

use super::cells::{Cells, many};
use crate::look;
use crate::screen::{Place, Row, Shown, is_rest};

/// The first sign whose letters may join or stand in another order than the cells. Every sign
/// before it takes one cell and one glyph.
const FIRST_OTHER: char = '\u{590}';
const JOINER: char = '\u{200d}';

/// Is text that is ready to draw, with the place where it goes.
pub(super) struct Ready {
    line: ShapedLine,
    at: Point<Pixels>,
}

impl Ready {
    pub(super) fn paint(&self, cells: &Cells, window: &mut Window, cx: &mut App) {
        let painted = self.line.paint(
            self.at,
            cells.size.height,
            TextAlign::Left,
            None,
            window,
            cx,
        );
        if let Err(error) = painted {
            tracing::warn!(%error, "a line of the terminal cannot be drawn");
        }
    }
}

/// Collects the signs of a line that can be shaped together.
#[derive(Default)]
struct Part {
    text: String,
    runs: Vec<TextRun>,
    start: usize,
}

impl Part {
    fn add(&mut self, cell: &Shown, cells: &Cells) {
        self.text.push(cell.sign);
        let run = run(cell, cell.sign.len_utf8(), cells);
        match self.runs.last_mut() {
            Some(last) if last.font == run.font && last.color == run.color => {
                last.len = last.len.saturating_add(run.len);
            }
            _ => self.runs.push(run),
        }
    }

    fn shape(&mut self, line: usize, cells: &Cells, window: &Window, ready: &mut Vec<Ready>) {
        let part = std::mem::take(self);
        if part.text.trim_end().is_empty() {
            return;
        }
        let shaped = window.text_system().shape_line(
            part.text.into(),
            cells.font_size,
            &part.runs,
            Some(cells.size.width),
        );
        ready.push(Ready {
            line: shaped,
            at: cells.corner(Place {
                line,
                column: part.start,
            }),
        });
    }
}

/// Shapes a line of the screen.
///
/// Plain letters go together, so that the font can join `->` into an arrow. Each other sign is
/// shaped by itself and stays in its cell, as in other terminals. So the letters of Arabic do not
/// join, and Hebrew and Arabic stand in the order in which the program wrote them.
pub(super) fn shape(
    row: &Row,
    line: usize,
    cells: &Cells,
    window: &Window,
    ready: &mut Vec<Ready>,
) {
    let mut part = Part::default();
    let mut column = 0;
    while let Some(cell) = row.cells.get(column) {
        let is_plain = cell.sign < FIRST_OTHER
            && cell.marks.is_none()
            && !cell.flags.intersects(Flags::WIDE_CHAR);
        if is_plain && !is_rest(cell.flags) {
            if part.text.is_empty() {
                part.start = column;
            }
            part.add(cell, cells);
            column = column.saturating_add(1);
            continue;
        }
        part.shape(line, cells, window, ready);
        let (text, count) = together(row, column);
        if !super::shapes::draws(cell.sign) && !is_rest(cell.flags) {
            let place = Place { line, column };
            ready.extend(alone(text, count, cell, place, cells, window));
        }
        column = column.saturating_add(count);
    }
    part.shape(line, cells, window, ready);
}

/// Returns a sign with all that belongs to it, and how many cells it takes.
///
/// A family, a flag or a hand with a color of skin is one picture out of several signs, which stand in cells of their own.
fn together(row: &Row, start: usize) -> (String, usize) {
    let mut text = String::new();
    let mut column = start;
    let mut flags = 0_usize;
    while let Some(cell) = row.cells.get(column) {
        let goes_on = text.ends_with(JOINER)
            || (matches!(cell.sign, '\u{1f3fb}'..='\u{1f3ff}') && column != start)
            || (flags == 1 && is_half_of_a_flag(cell.sign) && !text.is_empty());
        if !text.is_empty() && !goes_on {
            break;
        }
        flags = flags.saturating_add(usize::from(is_half_of_a_flag(cell.sign)));
        text.push(cell.sign);
        text.push_str(cell.marks.as_deref().unwrap_or_default());
        column = column.saturating_add(1);
        while row
            .cells
            .get(column)
            .is_some_and(|cell| cell.flags.contains(Flags::WIDE_CHAR_SPACER))
        {
            column = column.saturating_add(1);
        }
    }
    (text, column.saturating_sub(start).max(1))
}

/// <https://www.unicode.org/reports/tr51/#Flags>
fn is_half_of_a_flag(sign: char) -> bool {
    matches!(sign, '\u{1f1e6}'..='\u{1f1ff}')
}

/// Shapes one sign, and makes it smaller when it does not fit in its cells.
fn alone(
    text: String,
    count: usize,
    cell: &Shown,
    place: Place,
    cells: &Cells,
    window: &Window,
) -> Option<Ready> {
    if text.trim().is_empty() {
        return None;
    }
    let text = SharedString::from(text);
    let run = run(cell, text.len(), cells);
    let shape = |size: Pixels| {
        window
            .text_system()
            .shape_line(text.clone(), size, std::slice::from_ref(&run), None)
    };
    let room = cells.size.width * many(count);
    let mut line = shape(cells.font_size);
    if line.width() > room {
        line = shape(cells.font_size * (room / line.width()));
    }
    // A picture out of several signs has as much room as all of them, and needs that of one.
    let own = room.min(cells.size.width * 2.);
    let space = (own - line.width()).max(Pixels::ZERO) / 2.;
    Some(Ready {
        at: cells.corner(place) + point(space, Pixels::ZERO),
        line,
    })
}

fn run(cell: &Shown, len: usize, cells: &Cells) -> TextRun {
    let mut font = cells.font.clone();
    if cell.flags.contains(Flags::BOLD) {
        font.weight = FontWeight::BOLD;
    }
    if cell.flags.contains(Flags::ITALIC) {
        font.style = FontStyle::Italic;
    }
    TextRun {
        len,
        font,
        color: look::shown(cell.ink),
        ..TextRun::default()
    }
}

/// Shapes text that an input method has not written yet.
pub(super) fn shape_composing(
    text: SharedString,
    color: Hsla,
    at: Point<Pixels>,
    cells: &Cells,
    window: &Window,
) -> (Ready, Pixels) {
    let run = TextRun {
        len: text.len(),
        font: cells.font.clone(),
        color,
        ..TextRun::default()
    };
    let line = window
        .text_system()
        .shape_line(text, cells.font_size, &[run], None);
    let width = line.width();
    (Ready { line, at }, width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::for_tests;
    use crate::screen::Screen;

    fn parts(text: &str) -> Vec<(String, usize)> {
        let size = wrensmith_process::TerminalSize {
            columns: 20,
            lines: 1,
            width: 0,
            height: 0,
        };
        let mut screen = Screen::new(size, for_tests());
        screen.feed(text.as_bytes());
        let row = &screen.frame().rows[0];
        let mut parts = Vec::new();
        let mut column = 0;
        while column < 20 && row.cells[column].sign != ' ' {
            let part = together(row, column);
            column += part.1;
            parts.push(part);
        }
        parts
    }

    #[test]
    fn one_picture_out_of_several_signs_stays_together() {
        let part = |text: &str, count| (text.to_owned(), count);
        assert_eq!(
            parts("👩\u{200d}🚀x"),
            [part("👩\u{200d}🚀", 4), part("x", 1)]
        );
        assert_eq!(
            parts("🇳🇱🇧🇪"),
            [part("🇳🇱", parts("🇳🇱")[0].1), part("🇧🇪", parts("🇧🇪")[0].1)]
        );
        assert_eq!(parts("👍🏽")[0].0, "👍🏽");
        assert_eq!(parts("日本"), [part("日", 2), part("本", 2)]);
        assert_eq!(parts("e\u{301}"), [part("e\u{301}", 1)]);
    }
}
