// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! To whom the comments between two parts belong.

use wrensmith_bsn::trivia::{Piece, ends_in_line_comment, next_piece};

pub(crate) fn has_comment(trivia: &str) -> bool {
    trivia.contains('/')
}

/// Puts two pieces of space and comments behind each other. A line comment gets its new line.
///
/// A file can stop in the middle of a line end of Windows. Then only the other half comes.
pub(crate) fn glue(first: &str, second: &str, newline: &str) -> String {
    let between = if !ends_in_line_comment(first) || starts_new_line(second) {
        ""
    } else if first.ends_with('\r') {
        "\n"
    } else {
        newline
    };
    format!("{first}{between}{second}")
}

/// Whether a new line comes before anything else that a line comment would swallow.
fn starts_new_line(text: &str) -> bool {
    let rest = text.trim_start_matches([' ', '\t', '\r']);
    rest.starts_with('\n')
}

/// Divides what stands between two parts.
///
/// The first number ends the comment behind the part on the left. The second begins the comments
/// right above the part on the right. What stands between them belongs to nobody. An empty line
/// keeps a comment apart from what follows.
pub(crate) fn split(trivia: &str, has_left: bool, has_right: bool) -> (usize, usize) {
    if !has_comment(trivia) {
        return (0, trivia.len());
    }
    let (mut left, mut right, mut at) = (0, None, 0);
    // The comments on the line of the part on the left, when that line ends behind them.
    let mut on_line = has_left.then_some(0);
    while let Some(found) = next_piece(trivia, at) {
        let piece = trivia.get(at..found.end).unwrap_or_default();
        if found.piece == Piece::Space {
            let lines = piece.matches('\n').count();
            if lines > 0
                && let Some(end) = on_line.take()
            {
                left = end;
                right = None;
            }
            if lines > 1 {
                right = None;
            }
        } else {
            on_line = on_line.map(|_| found.end);
            right = right.or(Some(at));
        }
        at = found.end;
    }
    if !has_right && let Some(end) = on_line {
        return (end, trivia.len());
    }
    let right = right.filter(|_| has_right).unwrap_or(trivia.len());
    (left, right.max(left))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves(trivia: &str, left: bool, right: bool) -> (&str, &str, &str) {
        let (end, start) = split(trivia, left, right);
        let (before, rest) = trivia.split_at(start);
        let (left, free) = before.split_at(end);
        (left, free, rest)
    }

    #[test]
    fn a_comment_belongs_to_its_neighbour() {
        assert_eq!(halves("\n  ", true, true), ("", "\n  ", ""));
        assert_eq!(
            halves(" // of A\n  // of B\n  ", true, true),
            (" // of A", "\n  ", "// of B\n  ")
        );
        assert_eq!(
            halves("\n// of nobody\n\n// of B\n", true, true),
            ("", "\n// of nobody\n\n", "// of B\n")
        );
        assert_eq!(halves(" /* b */ ", true, true), ("", " ", "/* b */ "));
        assert_eq!(halves(" // of A", true, false), (" // of A", "", ""));
        assert_eq!(halves("// head\n\n", false, true), ("", "// head\n\n", ""));
        assert_eq!(halves("// of A\n", false, true), ("", "", "// of A\n"));
        assert_eq!(halves(" // x\n", false, false), ("", " // x\n", ""));
    }

    #[test]
    fn a_line_comment_swallows_nothing() {
        assert_eq!(glue("// a", " B", "\n"), "// a\n B");
        assert_eq!(glue("// a", "\n B", "\n"), "// a\n B");
        assert_eq!(glue("/* a */", "B", "\n"), "/* a */B");
        assert_eq!(glue("// a", "\r\nB", "\r\n"), "// a\r\nB");
        assert_eq!(glue("// a\r", "B", "\r\n"), "// a\r\nB");
    }
}
