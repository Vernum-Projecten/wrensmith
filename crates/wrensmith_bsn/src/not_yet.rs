// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What we read and the reader of Bevy does not.

use std::collections::BTreeMap;

use crate::read::read_notes;
use crate::{Limits, Mistake, Sink};

/// Something that the reader of Bevy 0.21 refuses or reads in another way than the macro, as it was merged on
/// 15 October 2026.
///
/// The macro `bsn!` of Bevy 0.20.1 has all of it, except where a repair is named.
/// <https://github.com/bevyengine/bevy/pull/26043>
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[non_exhaustive]
pub enum NotYet {
    /// A comment.
    Comment,
    /// The mark at the start that some programs of Windows write.
    ByteOrderMark,
    /// A scene or a template behind `@`.
    Template,
    /// A template behind `~`.
    TemplateValue,
    /// A value of the template itself, `@size: 3`.
    Property,
    /// Types in angle brackets.
    Generics,
    /// The name of another thing as a value, `#Door`.
    Reference,
    /// Several values in round brackets without a type.
    Tuple,
    /// `0..3`.
    Range,
    /// A letter in single quotes.
    Letter,
    /// A type that starts with `::` as a value.
    ValueFromRoot,
    /// A number as only Rust writes it, such as `1_000` or `2.0f32`.
    RustNumber,
    /// A name with letters outside of ASCII.
    UnicodeName,
    /// A number with a minus. Repair: <https://github.com/bevyengine/bevy/pull/27278>.
    NegativeNumber,
    /// An exponent without a point, `1e5`. The same repair.
    Exponent,
    /// A name that begins with `true` or `false`. The same repair.
    NameLikeBool,
    /// `\x` before a letter outside of ASCII, which ends the program. Repair:
    /// <https://github.com/bevyengine/bevy/pull/27279>.
    HexEscape,
    /// `\u{e9}`, `\'` or a `\` at the end of a line in a text. The macro reads them as Rust does. The file reader
    /// takes them letter for letter, and so do we.
    RustEscape,
    /// A `--` at the top, for a second thing. Bevy reads the first, and says nothing about the others. An
    /// error comes with <https://github.com/bevyengine/bevy/pull/27280>. The macro `bsn_list!`
    /// takes several.
    SeveralThings,
}

/// How often something was found, and where it was first.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NotYetFound {
    /// The first line that has it, counted from 1.
    pub line: usize,
    /// How often it is there.
    pub times: usize,
}

/// Collects places while a text is read.
#[derive(Debug, Default)]
pub(crate) struct Notes(BTreeMap<NotYet, (usize, usize)>);

impl Notes {
    pub(crate) fn add(&mut self, what: NotYet, at: usize) {
        let (_, times) = self.0.entry(what).or_insert((at, 0));
        *times = times.saturating_add(1);
    }

    fn with_lines(self, text: &str) -> BTreeMap<NotYet, NotYetFound> {
        let line = |at| {
            let before = text.get(..at).unwrap_or_default();
            before.matches('\n').count().saturating_add(1)
        };
        let found = self.0.into_iter().map(|(what, (at, times))| {
            let line = line(at);
            (what, NotYetFound { line, times })
        });
        found.collect()
    }
}

struct Nothing;

impl Sink<'_> for Nothing {}

/// Finds what the reader of Bevy 0.21 would refuse in a scene, or read in another way than the macro. Only the editor needs this.
///
/// # Errors
///
/// Returns the first mistake when the text is no scene for us either.
pub fn not_yet(text: &str, limits: Limits) -> Result<BTreeMap<NotYet, NotYetFound>, Mistake> {
    let notes = read_notes(text, limits, &mut Nothing)?;
    Ok(notes.with_lines(text))
}
