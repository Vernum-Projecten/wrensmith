// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

use super::typed::{Did, Typed};
use crate::screen::Frame;

/// Is one line of the screen as text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Line {
    text: String,
    /// The text goes on in the next line, because this one was too short.
    goes_on: bool,
}

/// Is the text of the screen, with the number of its first line since the start.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Lines {
    first: usize,
    columns: usize,
    rows: Vec<Line>,
    /// The line of the cursor, and how many bytes of its text stand before it.
    cursor: Option<(usize, usize)>,
}

/// Is a whole line of a program, which can take more than one of the screen.
struct Whole {
    /// Its first line on the screen.
    from: usize,
    text: String,
    /// How many bytes stand before the cursor, when it is in here.
    cursor: Option<usize>,
}

impl Lines {
    pub(super) fn of(frame: &Frame) -> Self {
        let mut cursor = None;
        let mut lines = Vec::new();
        for (number, row) in frame.rows.iter().enumerate() {
            let (mut text, columns) = row.text();
            if row.goes_on
                && columns
                    .last()
                    .is_none_or(|last| last.saturating_add(2) < row.cells.len())
            {
                // The space at the end of the screen stands between two words.
                text.push(' ');
            }
            if let Some(at) = frame.cursor.filter(|cursor| cursor.place.line == number) {
                let before = columns
                    .iter()
                    .take_while(|column| **column < at.place.column);
                let bytes = text.chars().take(before.count()).map(char::len_utf8).sum();
                cursor = Some((number, bytes));
            }
            lines.push(Line {
                text,
                goes_on: row.goes_on,
            });
        }
        Self {
            first: frame.passed,
            columns: frame.rows.first().map_or(0, |row| row.cells.len()),
            rows: lines,
            cursor,
        }
    }

    /// Returns the text from this line of the screen to the end of the whole line.
    fn whole(&self, from: usize) -> Option<Whole> {
        let mut whole = Whole {
            from,
            text: String::new(),
            cursor: None,
        };
        for (number, line) in self.rows.iter().enumerate().skip(from) {
            if let Some((_, bytes)) = self.cursor.filter(|(at, _)| *at == number) {
                whole.cursor = Some(whole.text.len().saturating_add(bytes));
            }
            whole.text.push_str(&line.text);
            if !line.goes_on {
                break;
            }
        }
        whole.text.truncate(whole.text.trim_end().len());
        (from < self.rows.len()).then_some(whole)
    }

    fn all(&self) -> Vec<Whole> {
        let begins = |number: &usize| {
            let before = number
                .checked_sub(1)
                .and_then(|before| self.rows.get(before));
            !before.is_some_and(|line| line.goes_on)
        };
        (0..self.rows.len())
            .filter(begins)
            .filter_map(|from| self.whole(from))
            .collect()
    }

    /// Returns what this other screen has at the place of a line of this one.
    fn there(&self, other: &Self, line: usize) -> Option<Whole> {
        let number = self.first.checked_add(line)?.checked_sub(other.first)?;
        other.whole(number)
    }

    /// Returns what is new since `before` and was not typed, a line for each.
    pub(super) fn since(&mut self, before: &Self, typed: &mut Typed) -> Vec<String> {
        // These went elsewhere on the screen. A program that fills it writes all of it again for one
        // change.
        // With another size, the lines have other numbers too.
        let has_other_size = (self.columns, self.rows.len()) != (before.columns, before.rows.len());
        let mut moved: Vec<String> = Vec::new();
        for old in before.all() {
            let is_above = before.first.saturating_add(old.from) < self.first;
            let now = before.there(self, old.from);
            let stays = now.is_some_and(|now| now.text.starts_with(&old.text));
            if has_other_size || !is_above && !stays {
                moved.push(old.text);
            }
        }
        let mut news = Vec::new();
        for line in self.all() {
            let is_older = self.first.saturating_add(line.from) < before.first;
            let old = self.there(before, line.from).unwrap_or(Whole {
                from: line.from,
                text: String::new(),
                cursor: None,
            });
            if line.text.is_empty() && old.text.is_empty() || is_older || line.text == old.text {
                continue;
            }
            if let Some(place) = moved.iter().position(|moved| is_same(moved, &line.text)) {
                moved.swap_remove(place);
                continue;
            }
            let said = if old.text.is_empty() {
                without_typed(&line, typed)
            } else {
                self.changed(&line, &old.text, typed)
            };
            news.extend(said.map(|text| text.trim().to_owned()));
        }
        news.retain(|text| !text.is_empty());
        news
    }

    /// Returns what is new in a line that had a text already.
    fn changed<'a>(&mut self, line: &'a Whole, old: &str, typed: &mut Typed) -> Option<&'a str> {
        let (start, end) = difference(old, &line.text);
        let new = line.text.get(start..end).unwrap_or_default();
        if new.trim().is_empty() {
            // The person took something away, or the program shows a shorter command.
            return (typed.did() == Did::Other).then_some(line.text.as_str());
        }
        let cursor = line.cursor.filter(|at| (start..end).contains(at));
        if let Some(at) = cursor.filter(|_| typed.did() == Did::Write) {
            let written = line.text.get(start..at).unwrap_or_default();
            if !written.trim().is_empty() && typed.is(written) {
                // A shell suggests the rest. It is said once the person takes it.
                self.cut(line.from, at);
                return None;
            }
        }
        if typed.is(new) {
            return None;
        }
        if !line.text.starts_with(old) {
            return without_typed(line, typed);
        }
        let added = line.text.get(old.len()..).unwrap_or_default();
        let answer = added.get(typed.end_of(added)..).unwrap_or_default();
        // A star for each sign of a password, or a point for each step, tells nothing.
        answer.contains(char::is_alphanumeric).then_some(answer)
    }

    /// Returns which of these lines go before the screen of `now` comes, as numbers on this screen.
    ///
    /// They are the ones that left it at the top. When a key brought another command, `is_recalled`, it is the line
    /// of the cursor.
    pub(super) fn that_go(&self, now: &Self, is_recalled: bool) -> Range<usize> {
        let passed = now.first.saturating_sub(self.first);
        if (self.columns, self.rows.len()) != (now.columns, now.rows.len()) {
            return 0..0;
        }
        if passed > 0 {
            return if passed < self.rows.len() {
                0..passed
            } else {
                0..0
            };
        }
        let line = now.cursor.filter(|_| is_recalled).and_then(|(cursor, _)| {
            let is_in = |line: &Whole| self.end_of(line.from) > cursor;
            now.all().into_iter().find(is_in)
        });
        let old = line.and_then(|line| Some((self.whole(line.from)?, line.text)));
        match old {
            Some((old, now)) if !now.starts_with(&old.text) => old.from..self.end_of(old.from),
            _ => 0..0,
        }
    }

    /// Returns the line of the screen behind the whole line that begins here.
    fn end_of(&self, from: usize) -> usize {
        let rows = self.rows.iter().skip(from);
        let more = rows.take_while(|row| row.goes_on).count();
        from.saturating_add(more).saturating_add(1)
    }

    /// Forgets the text behind this many bytes of a whole line, as if it were not there.
    fn cut(&mut self, from: usize, mut bytes: usize) {
        for line in self.rows.iter_mut().skip(from) {
            let goes_on = line.goes_on;
            let length = line.text.len();
            line.text.truncate(line.text.floor_char_boundary(bytes));
            bytes = bytes.saturating_sub(length);
            line.goes_on &= bytes > 0;
            if !goes_on {
                break;
            }
        }
    }
}

/// Returns a new line up to the text in it that the person typed.
fn without_typed<'a>(line: &'a Whole, typed: &mut Typed) -> Option<&'a str> {
    let is_here = line.cursor.is_some_and(|at| at >= line.text.len());
    if is_here && line.text.chars().all(is_star) {
        return None;
    }
    let start = typed.start_of(&line.text, is_here);
    line.text.get(..start.unwrap_or(line.text.len()))
}

/// Says whether programs show this sign in place of each one of a password.
const fn is_star(sign: char) -> bool {
    matches!(sign, '*' | '•' | '●')
}

/// Says whether a line is one of before, or that one with an empty field, as in the box of a tool
/// after what was in it was sent.
fn is_same(before: &str, now: &str) -> bool {
    let (start, end) = difference(before, now);
    let is_blank = |part: Option<&str>| part.unwrap_or_default().trim().is_empty();
    before == now
        || is_blank(now.get(start..end)) && !is_blank(now.get(..start)) && !is_blank(now.get(end..))
}

/// Returns where a text differs from the old one: the start and the end in the new text.
fn difference(old: &str, new: &str) -> (usize, usize) {
    let same = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
        pairs
            .take_while(|(old, new)| old == new)
            .map(|(sign, _)| sign.len_utf8())
            .sum()
    };
    let start = same(&mut old.chars().zip(new.chars()));
    let old = old.get(start..).unwrap_or_default();
    let rest = new.get(start..).unwrap_or_default();
    let end = same(&mut old.chars().rev().zip(rest.chars().rev()));
    (start, new.len().saturating_sub(end))
}
