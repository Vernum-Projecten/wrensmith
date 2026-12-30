// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::HashSet;
use std::time::{Duration, Instant};

use gpui_kit::accesskit::{Node, NodeId, Rect, TextDirection, TextPosition, TextSelection};
use gpui_kit::{A11ySubtreeBuilder, Context, Role, SharedString, Task};

use super::TerminalPanel;
use crate::paint::Cells;
use crate::screen::{Frame, Place};

/// How long nothing new has to come before a screen reader hears of it.
const PAUSE: Duration = Duration::from_millis(400);
/// How long it waits at most while a program goes on writing.
const LONGEST: Duration = Duration::from_secs(5);
/// How much text is said at once. Nobody listens to a whole build.
const MOST: usize = 1_500;
/// What a person types is already said by the screen reader.
const TYPED: Duration = Duration::from_millis(600);
/// How many signs of a line AccessKit can count.
const SIGNS: usize = 255;

/// Collects new lines for a screen reader.
#[derive(Debug, Default)]
pub(super) struct Reader {
    known: Lines,
    news: SharedString,
    since: Option<Instant>,
    task: Option<Task<()>>,
}

/// Is the text of the screen, with the number of its first line since the start.
#[derive(Clone, Debug, Default, PartialEq)]
struct Lines {
    first: usize,
    texts: Vec<String>,
    cursor: Option<usize>,
}

impl Lines {
    fn of(frame: &Frame) -> Self {
        Self {
            first: frame.above,
            texts: frame.rows.iter().map(|row| row.text().0).collect(),
            cursor: frame.cursor.map(|cursor| cursor.place.line),
        }
    }

    /// Returns the lines that are new since `before`.
    ///
    /// A line that only moved up is known. So is one with the same words, because programs that
    /// fill the screen write all of it again for one change.
    fn since(&self, before: &Self, was_typed: bool) -> String {
        // The line where the cursor was is the one that the person typed in.
        let typed = before
            .cursor
            .filter(|_| was_typed)
            .and_then(|line| line.checked_add(before.first))
            .and_then(|line| line.checked_sub(self.first));
        let known: HashSet<&str> = before.texts.iter().map(String::as_str).collect();
        let mut news = Vec::new();
        for (number, line) in self.texts.iter().enumerate() {
            let is_typed = typed == Some(number);
            let same_place = self
                .first
                .checked_add(number)
                .and_then(|number| number.checked_sub(before.first))
                .and_then(|number| before.texts.get(number));
            let is_known = known.contains(line.as_str()) && same_place.is_some()
                || same_place.is_some_and(|before| before == line);
            if !line.trim().is_empty() && !is_typed && !is_known {
                news.push(line.trim());
            }
        }
        let text = news.join("\n");
        // The last words matter most, such as an error after a build.
        let skipped = text.chars().count().saturating_sub(MOST);
        text.chars().skip(skipped).collect()
    }
}

impl Reader {
    /// Returns what a screen reader says next.
    pub(super) fn news(&self) -> SharedString {
        self.news.clone()
    }

    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }

    /// Tells that the screen changed. The text is only looked at after a pause.
    pub(super) fn has_news(&mut self, cx: &mut Context<TerminalPanel>) {
        let since = *self.since.get_or_insert_with(Instant::now);
        let rest = LONGEST.saturating_sub(since.elapsed()).min(PAUSE);
        // A newer change takes the place of the last one, up to the longest time.
        self.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(rest).await;
            // NOTE: a terminal that was closed has nothing to say.
            drop(this.update(cx, TerminalPanel::say_the_news));
        }));
    }
}

impl TerminalPanel {
    fn say_the_news(&mut self, cx: &mut Context<Self>) {
        self.reader.since = None;
        let Some(frame) = &self.frame else {
            return;
        };
        // Somebody who only looks at older lines did not make anything new.
        if frame.below > 0 {
            return;
        }
        let lines = Lines::of(frame);
        let was_typed = self
            .typing
            .last
            .is_some_and(|last| last.elapsed() < TYPED.saturating_add(PAUSE));
        let news = lines.since(&self.reader.known, was_typed);
        self.reader.known = lines;
        if !news.is_empty() {
            self.reader.news = news.into();
            cx.notify();
        }
    }
}

/// Is one piece of a line for a screen reader.
struct Run {
    text: String,
    lengths: Vec<u8>,
    words: Vec<u8>,
    positions: Vec<f32>,
    widths: Vec<f32>,
    bounds: Rect,
    /// The next one stands in the same line.
    goes_on: bool,
    place: Place,
}

/// Is the text of the screen as a screen reader wants it, with the place of every sign.
pub(super) struct Runs {
    runs: Vec<Run>,
    cursor: Option<Place>,
}

impl Runs {
    /// Takes the text out of a frame. Only somebody with a screen reader needs that.
    pub(super) fn new(frame: &Frame, cells: &Cells) -> Option<Self> {
        let scale = cells.scale;
        let width = f32::from(cells.size.width) * scale;
        let cursor = frame.cursor.map(|cursor| cursor.place);
        let mut runs = Vec::new();
        for (line, row) in frame.rows.iter().enumerate() {
            let mut signs: Vec<(String, usize)> = Vec::new();
            let (text, columns) = row.text();
            for (sign, column) in text.chars().zip(columns) {
                match signs.last_mut() {
                    Some((text, last)) if *last == column => text.push(sign),
                    _ => signs.push((sign.to_string(), column)),
                }
            }
            // The cursor often stands behind the last sign.
            if let Some(cursor) = cursor.filter(|cursor| cursor.line == line) {
                let from = signs.last().map_or(0, |(_, last)| last.saturating_add(1));
                signs.extend((from..cursor.column).map(|column| (" ".to_owned(), column)));
            }
            if !row.goes_on {
                let end = signs.last().map_or(0, |(_, last)| last.saturating_add(1));
                signs.push(("\n".to_owned(), end));
            }
            let count = signs.chunks(SIGNS).count();
            for (number, chunk) in signs.chunks(SIGNS).enumerate() {
                let start = chunk.first()?.1;
                let place = Place {
                    line,
                    column: start,
                };
                let bounds = cells.bounds(place, chunk.len());
                let edge = |length: gpui_kit::Pixels| f64::from(f32::from(length) * scale);
                runs.push(Run {
                    text: chunk.iter().map(|(text, _)| text.as_str()).collect(),
                    lengths: chunk
                        .iter()
                        .map(|(text, _)| u8::try_from(text.len()).unwrap_or(u8::MAX))
                        .collect(),
                    words: words(chunk),
                    positions: chunk
                        .iter()
                        .map(|(_, column)| width * crate::paint::many(column.saturating_sub(start)))
                        .collect(),
                    widths: vec![width; chunk.len()],
                    bounds: Rect {
                        x0: edge(bounds.origin.x),
                        y0: edge(bounds.origin.y),
                        x1: edge(bounds.origin.x + bounds.size.width),
                        y1: edge(bounds.origin.y + bounds.size.height),
                    },
                    goes_on: number.saturating_add(1) < count,
                    place,
                });
            }
        }
        Some(Self { runs, cursor })
    }

    /// Adds the text below the node of the terminal.
    pub(super) fn push(self, builder: &mut A11ySubtreeBuilder) {
        let ids: Vec<NodeId> = (0..self.runs.len())
            .map(|number| builder.synthetic_node_id(number))
            .collect();
        let mut caret = None;
        let mut before: Option<NodeId> = None;
        for (number, run) in self.runs.iter().enumerate() {
            let Some(id) = ids.get(number).copied() else {
                return;
            };
            let mut node = Node::new(Role::TextRun);
            node.set_text_direction(TextDirection::LeftToRight);
            node.set_value(run.text.as_str());
            node.set_character_lengths(run.lengths.as_slice());
            node.set_word_starts(run.words.as_slice());
            node.set_character_positions(run.positions.as_slice());
            node.set_character_widths(run.widths.as_slice());
            node.set_bounds(run.bounds);
            if let Some(before) = before.take() {
                node.set_previous_on_line(before);
            }
            if run.goes_on
                && let Some(next) = ids.get(number.saturating_add(1))
            {
                node.set_next_on_line(*next);
                before = Some(id);
            }
            if let Some(cursor) = self.cursor
                && cursor.line == run.place.line
                && cursor.column >= run.place.column
            {
                let index = cursor.column.saturating_sub(run.place.column);
                caret = Some(TextPosition {
                    node: id,
                    character_index: index.min(run.lengths.len().saturating_sub(1)),
                });
            }
            builder.push_child(id, node);
        }
        if let Some(at) = caret {
            builder.parent_node().set_text_selection(TextSelection {
                anchor: at,
                focus: at,
            });
        }
    }
}

/// Returns where words begin, as numbers of signs.
fn words(signs: &[(String, usize)]) -> Vec<u8> {
    let is_word = |sign: &(String, usize)| sign.0.chars().any(|sign| !sign.is_whitespace());
    let mut starts = Vec::new();
    let mut in_a_word = false;
    for (number, sign) in signs.iter().enumerate() {
        let now = is_word(sign);
        if now && !in_a_word {
            starts.extend(u8::try_from(number));
        }
        in_a_word = now;
    }
    starts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(first: usize, lines: &[&str], cursor: usize) -> Lines {
        Lines {
            first,
            texts: lines.iter().map(|line| (*line).to_owned()).collect(),
            cursor: Some(cursor),
        }
    }

    #[test]
    fn only_new_lines_are_said() {
        let before = lines(0, &["$ build", "one", "", ""], 2);
        // Two lines moved out at the top, and two new ones came.
        let after = lines(2, &["two", "three", "$", ""], 2);
        assert_eq!(after.since(&before, false), "two\nthree\n$");
        let moved = lines(1, &["one", "", "", ""], 1);
        assert_eq!(moved.since(&before, false), "");
        assert_eq!(before.since(&Lines::default(), false), "$ build\none");
    }

    #[test]
    fn typed_words_are_not_said_twice() {
        let before = lines(0, &["$ l", ""], 0);
        let after = lines(0, &["$ ls", ""], 0);
        assert_eq!(after.since(&before, true), "");
        assert_eq!(after.since(&before, false), "$ ls");
        let answered = lines(0, &["$ ls", "file", "$"], 2);
        assert_eq!(answered.since(&after, true), "file\n$");
    }

    #[test]
    fn a_long_output_is_cut_at_its_start() {
        let long = "a".repeat(MOST);
        let after = lines(0, &["first", &long, "last"], 2);
        let news = after.since(&Lines::default(), false);
        assert_eq!(news.chars().count(), MOST);
        assert!(news.ends_with("last") && !news.contains("first"));
    }

    #[test]
    fn a_screen_reader_can_go_from_word_to_word() {
        let signs: Vec<(String, usize)> = "ab  cd e"
            .chars()
            .enumerate()
            .map(|(column, sign)| (sign.to_string(), column))
            .collect();
        assert_eq!(words(&signs), [0, 4, 7]);
    }
}
