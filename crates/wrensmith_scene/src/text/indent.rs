// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The empty space at the start of lines.

use wrensmith_bsn::trivia::{Piece, next_piece};

/// The most signs that one step to the right has. More would not come from a person.
const WIDEST_UNIT: usize = 16;

/// Finds how far a scene moves its lines to the right for each level.
pub(crate) fn unit_of(text: &str) -> String {
    let first = text.lines().find_map(|line| {
        let space = leading(line);
        (!space.is_empty() && space.len() < line.trim_end().len()).then_some(space)
    });
    first
        .filter(|space| space.len() <= WIDEST_UNIT)
        .unwrap_or("    ")
        .to_owned()
}

/// Returns the empty space at the start of a line.
fn leading(line: &str) -> &str {
    let end = line.find(|sign| sign != ' ' && sign != '\t');
    line.get(..end.unwrap_or(line.len())).unwrap_or_default()
}

/// Returns the empty space at the start of the last line, when a line starts in this text.
pub(crate) fn line_indent(text: &str) -> Option<&str> {
    text.rsplit_once('\n').map(|(_, line)| leading(line))
}

/// Changes the start of each line, and writes its end as in the file. The lines inside a text in
/// quotes stay as they are, and those of a block comment only get the end.
///
/// The text can stop in the middle of a line, so the empty space at its end counts as a start.
pub(crate) fn reindent(text: &str, from: &str, to: &str, newline: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = next_piece(text, at) {
        let piece = text.get(at..found.end).unwrap_or_default();
        at = found.end;
        if !piece.contains('\n') || !matches!(found.piece, Piece::Space | Piece::BlockComment) {
            out.push_str(piece);
            continue;
        }
        let is_space = found.piece == Piece::Space;
        let mut lines = piece.split('\n').peekable();
        out.push_str(lines.next().unwrap_or_default().trim_end_matches('\r'));
        while let Some(line) = lines.next() {
            out.push_str(newline);
            if lines.peek().is_some() {
                // An empty line stays as it is, and so does one of a comment.
                out.push_str(line.trim_end_matches('\r'));
            } else if let Some(rest) = line.strip_prefix(from).filter(|_| is_space) {
                out.push_str(to);
                out.push_str(rest);
            } else {
                out.push_str(line);
            }
        }
    }
    out
}

/// Finds the space that every line but the first has in common.
pub(crate) fn common_indent(text: &str) -> String {
    let mut common: Option<&str> = None;
    let mut at = 0;
    while let Some(found) = next_piece(text, at) {
        let piece = text.get(at..found.end).unwrap_or_default();
        at = found.end;
        if found.piece == Piece::Space
            && found.end < text.len()
            && let Some((_, line)) = piece.rsplit_once('\n')
        {
            common = Some(common.map_or(line, |common| shared(common, line)));
        }
    }
    common.unwrap_or_default().to_owned()
}

fn shared<'a>(one: &'a str, other: &str) -> &'a str {
    let same = one.bytes().zip(other.bytes()).take_while(|(a, b)| a == b);
    one.get(..same.count()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_move_and_texts_stay() {
        let text = "A {\n    x: \"one\n    two\",\n\n    y: 1\n}";
        assert_eq!(
            reindent(text, "", "  ", "\n"),
            "A {\n      x: \"one\n    two\",\n\n      y: 1\n  }"
        );
        assert_eq!(reindent("\r\n    ", "    ", "\t", "\r\n"), "\r\n\t");
        assert_eq!(reindent("\n", "", "  ", "\n"), "\n  ");
        let comments = "// a\n/* b\n c */\r\n\"d\ne\"";
        assert_eq!(
            reindent(comments, "", "  ", "\r\n"),
            "// a\r\n  /* b\r\n c */\r\n  \"d\ne\""
        );
        assert_eq!(reindent("A\n  B", "    ", "", "\n"), "A\n  B");
    }

    #[test]
    fn the_first_moved_line_tells_the_unit() {
        assert_eq!(unit_of("A\n\n\tB\n\t\tC"), "\t");
        assert_eq!(unit_of("A\n   \nB [\n  C\n]"), "  ");
        assert_eq!(unit_of("A"), "    ");
    }

    #[test]
    fn the_common_space_leaves_out_the_first_line() {
        assert_eq!(common_indent("A\n    B\n      C\n"), "    ");
        assert_eq!(common_indent("A"), "");
    }
}
