// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What can be wrong with the text of a scene.

use std::fmt;

/// The most letters of the file that a mistake repeats.
const LONGEST_SIGN: usize = 40;

/// Something in the text that is no scene, with its place.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[error("line {line}, column {column}: {kind}{}", Shown(sign))]
pub struct Mistake {
    /// What is wrong.
    pub kind: MistakeKind,
    /// The line, counted from 1.
    pub line: usize,
    /// The letter in that line, counted from 1.
    pub column: usize,
    /// The sign in the file that is wrong, or nothing at the end of the file. It is a foreign
    /// text, and may hold signs that nobody sees.
    pub sign: String,
}

/// Writes the sign so that it cannot mislead.
struct Shown<'a>(&'a str);

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            Ok(())
        } else {
            write!(f, " (`{}`)", self.0.escape_debug())
        }
    }
}

impl Mistake {
    /// Finds the line and the sign for a place in the text.
    pub(crate) fn at(kind: MistakeKind, text: &str, start: usize, end: usize) -> Self {
        let before = text.get(..start).unwrap_or(text);
        let line = before.bytes().filter(|byte| *byte == b'\n').count();
        let in_line = before.rsplit('\n').next().unwrap_or_default();
        let sign = text.get(start..end).unwrap_or_default();
        Self {
            kind,
            line: line.saturating_add(1),
            column: in_line.chars().count().saturating_add(1),
            sign: sign.chars().take(LONGEST_SIGN).collect(),
        }
    }
}

/// The ways in which a text can be no scene.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, thiserror::Error)]
#[non_exhaustive]
pub enum MistakeKind {
    /// A letter that a scene never has, such as `$`.
    #[error("this letter does not belong in a scene")]
    UnknownSign,
    /// A sign in a place where another one is needed.
    #[error("this does not belong here")]
    WrongSign,
    /// The text stops in the middle. A bracket may be missing.
    #[error("the text ends too early, and a bracket may be missing")]
    EndsTooEarly,
    /// A text in quotes never ends.
    #[error("this text has no quote at its end")]
    OpenQuote,
    /// A block comment never ends.
    #[error("this comment does not end")]
    OpenComment,
    /// A number that nothing can read, such as `0x`.
    #[error("this is no number")]
    BadNumber,
    /// A number that is too large to be read.
    #[error("this number is too large")]
    NumberTooLarge,
    /// A letter in quotes that is not exactly one.
    #[error("there must be one letter between these quotes")]
    BadLetter,
    /// Code of Rust, which only the macro `bsn!` can hold.
    #[error("a scene file cannot hold code")]
    Code,
    /// A list of values in square brackets, which Bevy cannot read in a scene.
    #[error("Bevy has no lists of values in a scene")]
    ListOfValues,
    /// A name behind `#` that is a text in quotes.
    #[error("a name behind `#` has no quotes")]
    QuotedName,
    /// A field without a value.
    #[error("this field has no value")]
    FieldWithoutValue,
    /// A comma between two things. Bevy gave that up for `--`.
    #[error("things are kept apart with `--`")]
    CommaBetweenThings,
    /// Round brackets around a thing. Bevy gave that up.
    #[error("a thing has no round brackets around it")]
    BracketsAroundThing,
    /// More brackets inside each other than [`Limits::depth`](crate::Limits::depth).
    #[error("there are too many brackets inside each other")]
    TooDeep,
    /// More things and parts than [`Limits::parts`](crate::Limits::parts).
    #[error("the scene has too many things and components")]
    TooMany,
    /// More values in one part than [`Limits::values`](crate::Limits::values).
    #[error("a component has too many values")]
    TooManyValues,
    /// More bytes than [`Limits::bytes`](crate::Limits::bytes).
    #[error("the scene is too large")]
    TooLarge,
    /// Something else than the one part or value that was asked for.
    #[error("only one is expected here")]
    MoreThanOne,
}
