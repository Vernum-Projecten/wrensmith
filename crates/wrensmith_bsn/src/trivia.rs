// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finding the comments, the texts and the empty space in a piece of a scene.
//!
//! It knows no grammar, so it also works on a part of a file. The editor needs this to change a file
//! and keep the rest. A game that loads a scene does not.

use crate::work::looked_at;

/// What a part of the text is, without knowing what it means.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Piece {
    /// Spaces, tabs and new lines.
    Space,
    /// A comment that ends with its line. The new line does not belong to it.
    LineComment,
    /// A comment between `/*` and `*/`.
    BlockComment,
    /// A text or a letter in quotes.
    Quoted,
    /// Everything else, up to the next piece of another kind.
    Other,
}

impl Piece {
    /// Whether it means nothing to a game.
    #[must_use]
    pub const fn is_trivia(self) -> bool {
        matches!(self, Self::Space | Self::LineComment | Self::BlockComment)
    }
}

/// A piece, and where it ends.
#[derive(Clone, Copy, Debug)]
pub struct FoundPiece {
    /// What it is.
    pub piece: Piece,
    /// The place in the text behind it.
    pub end: usize,
    /// False when the text ended before the comment or the quotes did.
    pub closed: bool,
}

/// Finds the piece that begins at a place, or nothing at the end.
#[must_use]
pub fn next_piece(text: &str, at: usize) -> Option<FoundPiece> {
    if let Some(found) = next_trivia(text, at) {
        return Some(found);
    }
    let bytes = text.as_bytes().get(at..)?;
    let (piece, length, closed) = match bytes {
        [] => return None,
        [quote @ (b'"' | b'\''), ..] => {
            let (length, closed) = quoted(bytes, *quote);
            (Piece::Quoted, length, closed)
        }
        [_, rest @ ..] => {
            let ends = |byte: &u8| is_space(*byte) || matches!(byte, b'/' | b'"' | b'\'');
            let more = rest.iter().take_while(|byte| !ends(byte)).count();
            (Piece::Other, more.saturating_add(1), true)
        }
    };
    Some(found(piece, at, length, closed))
}

/// Finds the space or the comment that begins at a place.
///
/// It looks no further when something else begins there. The reader asks at each sign, and going to
/// the end of [`Piece::Other`] every time would take for ever in a long text without spaces.
pub(crate) fn next_trivia(text: &str, at: usize) -> Option<FoundPiece> {
    let bytes = text.as_bytes().get(at..)?;
    let (piece, length, closed) = match bytes {
        [first, ..] if is_space(*first) => {
            let length = bytes.iter().take_while(|byte| is_space(**byte)).count();
            (Piece::Space, length, true)
        }
        [b'/', b'/', ..] => (Piece::LineComment, line_comment(bytes), true),
        [b'/', b'*', ..] => {
            let (length, closed) = block_comment(bytes);
            (Piece::BlockComment, length, closed)
        }
        _ => return None,
    };
    Some(found(piece, at, length, closed))
}

fn found(piece: Piece, at: usize, length: usize, closed: bool) -> FoundPiece {
    looked_at(length);
    FoundPiece {
        piece,
        end: at.saturating_add(length),
        closed,
    }
}

/// Measures a line comment. The end of its line does not belong to it, also when Windows wrote that
/// with two signs.
fn line_comment(bytes: &[u8]) -> usize {
    let line = bytes.iter().take_while(|byte| **byte != b'\n').count();
    let line = bytes.get(..line).unwrap_or_default();
    let ends = line.iter().rev().take_while(|byte| **byte == b'\r');
    line.len().saturating_sub(ends.count())
}

/// The reader of Bevy knows these four, and no other empty space of Unicode.
const fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

/// Measures a block comment. One inside another counts, as in Rust.
fn block_comment(bytes: &[u8]) -> (usize, bool) {
    let (mut at, mut depth) = (0_usize, 0_usize);
    loop {
        match bytes.get(at..).unwrap_or_default() {
            [] => return (bytes.len(), false),
            [b'/', b'*', ..] => {
                depth = depth.saturating_add(1);
                at = at.saturating_add(2);
            }
            [b'*', b'/', ..] => {
                depth = depth.saturating_sub(1);
                at = at.saturating_add(2);
                if depth == 0 {
                    return (at, true);
                }
            }
            [..] => at = at.saturating_add(1),
        }
    }
}

fn quoted(bytes: &[u8], quote: u8) -> (usize, bool) {
    let mut at = 1_usize;
    loop {
        match bytes.get(at) {
            None => return (bytes.len(), false),
            Some(byte) if *byte == quote => return (at.saturating_add(1), true),
            // The sign behind it belongs to it, also when that is a quote.
            Some(b'\\') => at = at.saturating_add(2),
            Some(_) => at = at.saturating_add(1),
        }
    }
}

/// Whether a text holds only empty space and comments that end.
#[must_use]
pub fn is_trivia(text: &str) -> bool {
    let mut at = 0;
    while let Some(found) = next_piece(text, at) {
        if !found.piece.is_trivia() || !found.closed {
            return false;
        }
        at = found.end;
    }
    true
}

/// Whether the text ends inside a line comment, so that only a new line may follow.
#[must_use]
pub fn ends_in_line_comment(text: &str) -> bool {
    let line = text.rsplit('\n').next().unwrap_or_default();
    if !line.contains("//") {
        return false;
    }
    let (mut at, mut is_in_comment) = (0, false);
    while let Some(found) = next_piece(text, at) {
        let piece = text.get(at..found.end).unwrap_or_default();
        is_in_comment = match found.piece {
            Piece::LineComment => true,
            // Only the first half of the line end of Windows can follow a comment.
            Piece::Space => is_in_comment && !piece.contains('\n'),
            _ => false,
        };
        at = found.end;
    }
    is_in_comment
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_comment_ends_after_those_inside_it() {
        let found = next_piece("/* a /* b */ c */ d", 0).unwrap();
        assert_eq!((found.end, found.closed), (17, true));
        assert!(!next_piece("/* a /* b */", 0).unwrap().closed);
    }

    #[test]
    fn a_line_comment_ends_before_its_line_end() {
        for text in ["// a", "// a\n", "// a\r\n", "// a\r"] {
            assert_eq!(next_piece(text, 0).unwrap().end, 4, "{text:?}");
        }
        assert_eq!(next_piece("// a\rb\r\n", 0).unwrap().end, 6);
    }

    #[test]
    fn a_quote_behind_a_backslash_ends_nothing() {
        let found = next_piece(r#""a \" b" c"#, 0).unwrap();
        assert_eq!((found.end, found.closed), (8, true));
        assert!(!next_piece(r#""a \"#, 0).unwrap().closed);
    }

    #[test]
    fn only_the_last_line_can_end_in_a_line_comment() {
        assert!(ends_in_line_comment("A // b"));
        assert!(ends_in_line_comment("A // b\r"));
        assert!(!ends_in_line_comment("A // b\r\n"));
        assert!(!ends_in_line_comment("A // b\n"));
        assert!(!ends_in_line_comment("A /* // */"));
        assert!(!ends_in_line_comment("\"http://b\""));
    }
}
