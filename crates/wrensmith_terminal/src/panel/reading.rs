// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;

use gpui_kit::accesskit::{Node, NodeId, Rect, TextDirection, TextPosition, TextSelection};
use gpui_kit::{A11ySubtreeBuilder, Role};

use crate::paint::Cells;
use crate::screen::{Frame, Place};

/// How many signs of a line AccessKit can count.
const SIGNS: usize = 255;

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
    pub(super) fn new(frame: &Frame, without: &Range<usize>, cells: &Cells) -> Option<Self> {
        let scale = cells.scale;
        let width = f32::from(cells.size.width) * scale;
        let cursor = frame.cursor.map(|cursor| cursor.place);
        let mut runs = Vec::new();
        for (line, row) in frame.rows.iter().enumerate() {
            let is_gone = without.contains(&line);
            // A screen without any text has no place for text, and then nobody hears what comes into it.
            if is_gone && (line > 0 || without.len() < frame.rows.len()) {
                continue;
            }
            let mut signs: Vec<(String, usize)> = Vec::new();
            let (text, columns) = if is_gone {
                Default::default()
            } else {
                row.text()
            };
            for (sign, column) in text.chars().zip(columns) {
                match signs.last_mut() {
                    Some((text, last)) if *last == column => text.push(sign),
                    _ => signs.push((sign.to_string(), column)),
                }
            }
            // The cursor often stands behind the last sign.
            if let Some(cursor) = cursor.filter(|cursor| cursor.line == line && !is_gone) {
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
