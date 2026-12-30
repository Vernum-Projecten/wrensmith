// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pieces of a scene file, and what stands between its signs.

mod indent;
mod split;

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

pub(crate) use indent::{common_indent, line_indent, reindent, unit_of};
pub(crate) use split::{glue, has_comment, split};

/// A piece of text that shares its memory with the file that it comes from.
///
/// An edit replaces whole pieces, so taking one out for undo copies nothing.
#[derive(Clone, Default)]
pub(crate) struct Text {
    whole: Option<Arc<str>>,
    start: u32,
    end: u32,
}

impl Text {
    pub(crate) fn as_str(&self) -> &str {
        let whole = self.whole.as_deref().unwrap_or_default();
        whole
            .get(large(self.start)..large(self.end))
            .unwrap_or_default()
    }

    /// Takes a piece out of this one.
    pub(crate) fn slice(&self, range: Range<usize>) -> Self {
        if range.is_empty() {
            return Self::default();
        }
        Self {
            whole: self.whole.clone(),
            start: self.start.saturating_add(small(range.start)),
            end: self.start.saturating_add(small(range.end)).min(self.end),
        }
    }

    /// Copies the piece, so that it no longer keeps its whole file in memory.
    pub(crate) fn on_its_own(&self) -> Self {
        Self::from(self.as_str())
    }

    pub(crate) fn len(&self) -> usize {
        large(self.end.saturating_sub(self.start))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Shortens a place in a file. A scene has at most 16 MiB, so nothing is lost.
pub(crate) fn small(place: usize) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

pub(crate) fn large(place: u32) -> usize {
    usize::try_from(place).unwrap_or(usize::MAX)
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self {
            whole: (!text.is_empty()).then(|| Arc::from(text)),
            start: 0,
            end: small(text.len()),
        }
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::from(text.as_str())
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Text {}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}
