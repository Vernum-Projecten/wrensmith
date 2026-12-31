// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

use alacritty_terminal::term::cell::Flags;

use super::typed::{Did, Typed, bare, is_star, place_after};
use crate::screen::Frame;

/// Is one line of the screen as text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Line {
    text: String,
    /// The text goes on in the next line, because this one was too short.
    goes_on: bool,
    /// Which bytes the person typed, and what a shell suggests behind them. They are no news.
    typed: Vec<Range<usize>>,
}

/// Is the text of the screen, with the number of its first line since the start.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Lines {
    first: usize,
    /// How often the program cleared the screen.
    cleared: usize,
    columns: usize,
    rows: Vec<Line>,
    /// The line of the cursor, and how many bytes of its text stand before it. A program can hide it while it
    /// writes, and then this is the last place.
    cursor: Option<(usize, usize)>,
    is_cursor_hidden: bool,
    /// The line of the cursor ends with a suggestion.
    has_hint: bool,
}

/// Is a whole line of a program, which can take more than one of the screen.
#[derive(Default)]
struct Whole {
    /// Its first line on the screen.
    from: usize,
    text: String,
    /// The text without what the person typed.
    news: String,
    /// How many bytes stand before the cursor, when it is in here.
    cursor: Option<usize>,
}

impl Lines {
    pub(super) fn of(frame: &Frame) -> Self {
        let mut cursor = None;
        let mut rows = Vec::new();
        for (number, row) in frame.rows.iter().enumerate() {
            let (mut text, columns) = row.text();
            let ends_with_a_space = row.cells.last().is_some_and(|cell| {
                cell.sign == ' ' && !cell.flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
            });
            if row.goes_on && ends_with_a_space {
                // The space at the end of the screen stands between two words.
                text.push(' ');
            }
            if let Some(at) = frame.cursor.filter(|cursor| cursor.place.line == number) {
                let before = columns
                    .iter()
                    .take_while(|column| **column < at.place.column);
                let signs = if frame.is_line_full {
                    columns.len()
                } else {
                    before.count()
                };
                let bytes = text.chars().take(signs).map(char::len_utf8).sum();
                cursor = Some((number, bytes));
            }
            rows.push(Line {
                text,
                goes_on: row.goes_on,
                typed: Vec::new(),
            });
        }
        Self {
            first: frame.passed,
            cleared: frame.cleared,
            columns: frame.rows.first().map_or(0, |row| row.cells.len()),
            rows,
            is_cursor_hidden: cursor.is_none(),
            cursor,
            has_hint: false,
        }
    }

    /// Returns the text from this line of the screen to the end of the whole line.
    fn whole(&self, from: usize) -> Option<Whole> {
        let mut whole = Whole {
            from,
            ..Whole::default()
        };
        for (number, line) in self.rows.iter().enumerate().skip(from) {
            if let Some((_, bytes)) = self.cursor.filter(|(at, _)| *at == number) {
                whole.cursor = Some(whole.text.len().saturating_add(bytes));
            }
            whole.text.push_str(&line.text);
            let mut at = 0;
            for typed in &line.typed {
                whole
                    .news
                    .push_str(line.text.get(at..typed.start).unwrap_or_default());
                at = typed.end;
            }
            whole.news.push_str(line.text.get(at..).unwrap_or_default());
            if !line.goes_on {
                break;
            }
        }
        for text in [&mut whole.text, &mut whole.news] {
            text.truncate(text.trim_end().len());
        }
        (from < self.rows.len()).then_some(whole)
    }

    fn all(&self) -> Vec<Whole> {
        (0..self.rows.len())
            .filter(|number| self.start_of(*number) == *number)
            .filter_map(|from| self.whole(from))
            .collect()
    }

    /// Returns the first line of the screen of the whole line that this one is in.
    fn start_of(&self, row: usize) -> usize {
        let before = self.rows.get(..row).unwrap_or_default();
        let more = before.iter().rev().take_while(|line| line.goes_on).count();
        row.saturating_sub(more)
    }

    /// Returns the line of the screen behind the whole line that begins here.
    fn end_of(&self, from: usize) -> usize {
        let rows = self.rows.iter().skip(from);
        let more = rows.take_while(|row| row.goes_on).count();
        from.saturating_add(more).saturating_add(1)
    }

    /// Returns which line of the other screen has the number of this one.
    fn place_in(&self, other: &Self, row: usize) -> Option<usize> {
        let place = self.first.checked_add(row)?.checked_sub(other.first)?;
        (place < other.rows.len()).then_some(place)
    }

    fn has_the_size_of(&self, other: &Self) -> bool {
        (self.columns, self.rows.len()) == (other.columns, other.rows.len())
    }

    /// Finds what the person typed on this screen, which came right after `before`.
    pub(super) fn find_typed(&mut self, before: &Self, typed: &mut Typed) {
        if !self.has_the_size_of(before) {
            // Each line has another place, and nothing tells which is which.
            return;
        }
        self.keep_typed(before, typed.did());
        if self.is_cursor_hidden {
            self.has_hint = before.has_hint;
            let last = before.cursor;
            self.cursor = last.and_then(|(row, at)| Some((before.place_in(self, row)?, at)));
        }
        let mut last = None;
        if let Some((row, _)) = before.cursor {
            last = self.find_at_the_cursor(before, row, typed);
        }
        let passed = self.first > before.first;
        let is_long = self.rows.first().is_some_and(|row| row.goes_on);
        for line in self.all() {
            let is_new = || {
                let old = self.place_in(before, line.from);
                old.and_then(|old| before.whole(old))
                    .is_none_or(|old| old.text != line.text)
            };
            if line.text.is_empty() || Some(line.from) == last || !is_new() {
                continue;
            }
            let is_at_the_top = line.from == 0 && passed;
            let start = if is_at_the_top && is_long && typed.is_part_of_a_long_one(&line.text) {
                Some(0)
            } else if let Some(prompt) = before.prompt_of(&line.text, typed) {
                Some(prompt)
            } else if is_at_the_top || last.is_some_and(|last| self.end_of(last) == line.from) {
                typed.shown_at_the_end(&line.text)
            } else {
                None
            };
            if let Some(start) = start {
                self.mark(line.from, start..line.text.len());
                last = Some(line.from);
            }
        }
    }

    /// Returns where typed text begins that a shell shows again behind the prompt that it had before.
    fn prompt_of(&self, text: &str, typed: &mut Typed) -> Option<usize> {
        let mut rows = self.rows.iter().rev();
        let prompt = rows.find_map(|row| {
            let end = row.typed.first()?.start;
            row.text
                .get(..end)
                .map(bare)
                .filter(|prompt| !prompt.is_empty())
        });
        let mut prompts = prompt
            .into_iter()
            .chain(self.cursor.and_then(|(row, bytes)| {
                let text = self.rows.get(row)?.text.get(..bytes)?;
                Some(bare(text)).filter(|text| !text.is_empty())
            }));
        prompts.find_map(|prompt| {
            let end = place_after(text, prompt.chars().count());
            let is_it = bare(text.get(..end)?) == prompt && end < text.len();
            (is_it && typed.is_shown_again(text.get(end..)?)).then_some(end)
        })
    }

    /// Finds text that was typed where the cursor stood before. Returns the line that it is in.
    fn find_at_the_cursor(
        &mut self,
        before: &Self,
        row: usize,
        typed: &mut Typed,
    ) -> Option<usize> {
        // The start of a long line can have left the screen.
        let mut rows = before.start_of(row)..=row;
        let old_from = rows.find(|row| before.place_in(self, *row).is_some())?;
        let old = before.whole(old_from)?;
        let from = before.place_in(self, old_from)?;
        let line = self.whole(from)?;
        if line.cursor == Some(line.text.len()) && typed.is_shown_again(&line.text) {
            // The program put it in the place of its question, as `less` does with a search.
            self.mark(from, 0..line.text.len());
            return Some(from);
        }
        // A sign before it can have become another one, such as a star, so this counts signs.
        let signs = old
            .text
            .get(..old.cursor?.min(old.text.len()))?
            .chars()
            .count();
        let at = line.text.char_indices().nth(signs);
        let at = at.map_or(line.text.len(), |(at, _)| at);
        let text = line.text.get(at..)?;
        let cursor = line.cursor.and_then(|cursor| cursor.checked_sub(at));
        let is_first = line.text.get(..at)?.trim().is_empty();
        let shown = typed.shown_at(text, cursor, is_first);
        let end = at.saturating_add(shown.unwrap_or_default());
        let mut place = shown.map(|_| at..end);
        if place.is_none() {
            // The cursor can have been elsewhere for a moment, but only what the person typed came into the line.
            let (start, end) = difference(&old.text, &line.text);
            let is_only_more =
                old.text.len().saturating_add(end) == line.text.len().saturating_add(start);
            let new = line.text.get(start..end).filter(|_| is_only_more);
            place = new
                .filter(|new| typed.is_written_again(new))
                .map(|_| start..end);
        }
        let shown = place.is_some();
        if let Some(place) = place {
            self.mark(from, place);
        }
        let rest = |line: &Whole| {
            let rest = line.cursor.and_then(|at| line.text.get(at..));
            rest.map_or_default(bare)
        };
        let suggested = rest(&line);
        let is_new = before.has_hint || shown && rest(&old) != suggested;
        if typed.did() == Did::Write && is_new && !self.is_cursor_hidden && !suggested.is_empty() {
            // A shell suggests the rest. It is news once the person takes it.
            self.has_hint = true;
            self.mark(from, line.cursor?..line.text.len());
        }
        shown.then_some(from)
    }

    /// Takes over what the person typed in lines that are still there.
    fn keep_typed(&mut self, before: &Self, did: Did) {
        let mut others: Vec<&Line> = Vec::new();
        for (number, old) in before.rows.iter().enumerate() {
            let now = before.place_in(self, number);
            let now = now.and_then(|now| self.rows.get(now));
            if !old.typed.is_empty() && now.is_none_or(|now| now.text != old.text) {
                others.push(old);
            }
        }
        let hint = before
            .cursor
            .filter(|_| before.has_hint)
            .map(|(row, _)| row);
        for number in 0..self.rows.len() {
            let place = self.place_in(before, number);
            let old = place.and_then(|place| before.rows.get(place));
            let Some(line) = self.rows.get_mut(number) else {
                continue;
            };
            let same = old.filter(|old| old.text == line.text);
            let moved = || others.iter().find(|old| old.text == line.text).copied();
            if let Some(old) = same.or_else(moved) {
                line.typed.clone_from(&old.typed);
            } else if let Some(old) = old.filter(|_| did != Did::Other) {
                line.typed = still_there(old, &line.text);
            }
            if hint.is_some() && hint == place && !self.is_cursor_hidden {
                // The suggestion is found anew each time.
                line.typed.pop();
            }
        }
    }

    /// Marks a part of a whole line as typed.
    fn mark(&mut self, from: usize, part: Range<usize>) {
        let mut start = 0_usize;
        for line in self.rows.iter_mut().skip(from) {
            let end = start.saturating_add(line.text.len());
            let here = part.start.max(start)..part.end.min(end);
            if here.start < here.end {
                let here = here.start.saturating_sub(start)..here.end.saturating_sub(start);
                line.typed
                    .retain(|old| old.end <= here.start || old.start >= here.end);
                line.typed.push(here);
                line.typed.sort_by_key(|part| part.start);
            }
            start = end;
            if !line.goes_on {
                break;
            }
        }
    }

    /// Returns what is new since `before` and was not typed, a line for each.
    pub(super) fn since(&self, before: &Self, is_cleared: bool, did: Did) -> Vec<String> {
        let has_other_size = !self.has_the_size_of(before);
        let empty = Self::default();
        let before = if is_cleared { &empty } else { before };
        let had_nothing = before.rows.is_empty();
        // These went elsewhere on the screen. A program that fills it writes all of it again for one
        // change.
        let mut moved: Vec<String> = Vec::new();
        for old in before.all() {
            let now = before.place_in(self, old.from);
            let now = now.and_then(|now| self.whole(now));
            let stays = now.is_some_and(|now| bare(&now.news).starts_with(&bare(&old.news)));
            let is_above = before.first.saturating_add(old.from) < self.first;
            if has_other_size || !is_above && !stays {
                moved.push(bare(&old.news));
            }
            if has_other_size {
                moved.push(bare(&old.text));
            }
        }
        let mut news = Vec::new();
        for line in self.all() {
            let new = bare(&line.news);
            let is_older = self.first.saturating_add(line.from) < before.first && !had_nothing;
            let is_hidden = line.cursor.is_some() && new.chars().all(is_star);
            if new.is_empty() || is_older || is_hidden {
                continue;
            }
            let old = self.place_in(before, line.from);
            let old = old.and_then(|old| before.whole(old)).unwrap_or_default();
            if new == bare(&old.news) {
                continue;
            }
            // In another size, only the end of the first line can be there.
            let is_a_part = |moved: &String| {
                has_other_size
                    && line.from == 0
                    && !moved.is_empty()
                    && (moved.ends_with(&new) || new.ends_with(moved.as_str()))
            };
            if let Some(place) = moved
                .iter()
                .position(|moved| *moved == new || is_a_part(moved))
            {
                moved.swap_remove(place);
                continue;
            }
            news.extend(added(&line, &old, did).map(|text| text.trim().to_owned()));
        }
        news.retain(|text| !text.is_empty());
        news
    }

    /// Says whether a command emptied the screen since the person sent it, so that everything there is an answer.
    ///
    /// `asked` is the screen when they did. Nothing means that this is not known yet.
    pub(super) fn was_cleared_since(&self, asked: &Self) -> Option<bool> {
        let below = asked
            .cursor
            .and_then(|(row, _)| asked.rows.get(row.saturating_add(1)..));
        let is_last = below.is_some_and(|rows| rows.iter().all(|row| row.text.trim().is_empty()));
        if !is_last {
            // A tool that draws all again has more below the line in which the person types.
            return Some(false);
        }
        let is_cleared = self.cleared != asked.cleared || self.lost_all_typed(asked);
        is_cleared.then_some(true)
    }

    /// Says whether no typed line is left, and the program writes above the place where it was.
    ///
    /// Windows empties the screen line by line for PowerShell, so nothing else tells.
    fn lost_all_typed(&self, before: &Self) -> bool {
        let rows = before.rows.iter().enumerate();
        let mut typed = rows
            .filter(|(_, row)| !row.typed.is_empty())
            .filter_map(|(number, old)| Some((self.rows.get(before.place_in(self, number)?)?, old)))
            .peekable();
        let is_above = |(now, old): (usize, usize)| {
            self.first.saturating_add(now) <= before.first.saturating_add(old)
        };
        let cursors = self.cursor.zip(before.cursor);
        typed.peek().is_some()
            && typed.all(|(now, old)| !now.text.starts_with(&old.text))
            && cursors.is_some_and(|((now, _), (old, _))| is_above((now, old)))
    }

    /// Returns which of these lines go before the screen of `now` comes, as numbers on this screen.
    ///
    /// They are the ones that left it at the top. When a key brought another command, `is_recalled`, it is the line
    /// of the cursor.
    pub(super) fn that_go(&self, now: &Self, is_recalled: bool) -> Range<usize> {
        if !self.has_the_size_of(now) {
            return 0..0;
        }
        let passed = now.first.saturating_sub(self.first);
        if passed > 0 {
            return if passed < self.rows.len() {
                0..passed
            } else {
                0..0
            };
        }
        let from = now
            .cursor
            .filter(|_| is_recalled)
            .map(|(row, _)| now.start_of(row));
        let both = from.and_then(|from| Some((self.whole(from)?, now.whole(from)?)));
        match both {
            Some((old, now)) if !now.text.starts_with(&old.text) => old.from..self.end_of(old.from),
            _ => 0..0,
        }
    }
}

/// Returns what is new in a line that had another text before.
fn added<'a>(line: &'a Whole, old: &Whole, did: Did) -> Option<&'a str> {
    let (new, old) = (bare(&line.news), bare(&old.news));
    if !old.is_empty() && new.starts_with(&old) {
        let start = place_after(&line.news, old.chars().count());
        let added = line.news.get(start..)?;
        // A star for each sign of a password, or a point for each step, tells nothing.
        let says_nothing = |sign| is_star(sign) || matches!(sign, '.' | '…' | ' ');
        return (!added.chars().all(says_nothing)).then_some(added);
    }
    let is_recalled = did == Did::Other && line.cursor.is_some();
    if !is_recalled && old.starts_with(&new) {
        // The person took something away.
        return None;
    }
    Some(if is_recalled { &line.text } else { &line.news })
}

/// Returns which typed parts of a line are still in its new text.
fn still_there(old: &Line, new: &str) -> Vec<Range<usize>> {
    let (start, end) = difference(&old.text, new);
    let old_end = old.text.len().saturating_sub(new.len().saturating_sub(end));
    let mut parts = Vec::new();
    for part in &old.typed {
        let before = part.start..part.end.min(start);
        let moved = |at: usize| at.saturating_sub(old_end).saturating_add(end);
        let after = moved(part.start.max(old_end))..moved(part.end.max(old_end));
        parts.extend(
            [before, after]
                .into_iter()
                .filter(|part| part.start < part.end),
        );
    }
    parts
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
