// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A change as a person reads it before it is written.

use super::TextChange;

/// So many lines stand around a change, so that a person sees where it is.
const AROUND: usize = 2;

/// One line of a file that changes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChangedLine<'a> {
    /// What becomes of it.
    pub kind: LineKind,
    /// Its number, in the old file for a line that goes and in the new one for every other.
    pub number: usize,
    /// The line without its end.
    pub text: &'a str,
}

/// What becomes of a line.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineKind {
    /// It stays, and shows where the change is.
    Stays,
    /// It goes.
    Goes,
    /// It is new.
    New,
}

impl TextChange {
    /// Returns the lines that go and the new ones in one piece, with a few lines around them.
    #[must_use]
    pub fn lines(&self) -> Vec<ChangedLine<'_>> {
        let old: Vec<&str> = self.before.lines().collect();
        let new: Vec<&str> = self.after.lines().collect();
        let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let from_the_end = old.iter().rev().zip(new.iter().rev());
        let last = from_the_end.take_while(|(a, b)| a == b).count();
        // A line that is the same from both sides counts once.
        let last = last.min(old.len().min(new.len()).saturating_sub(first));
        let old_end = old.len().saturating_sub(last);
        let new_end = new.len().saturating_sub(last);
        let behind = new_end.saturating_add(AROUND);
        [
            part(&new, first.saturating_sub(AROUND), first, LineKind::Stays),
            part(&old, first, old_end, LineKind::Goes),
            part(&new, first, new_end, LineKind::New),
            part(&new, new_end, behind, LineKind::Stays),
        ]
        .concat()
    }
}

fn part<'a>(lines: &[&'a str], from: usize, to: usize, kind: LineKind) -> Vec<ChangedLine<'a>> {
    let lines = lines.iter().enumerate().take(to).skip(from);
    let lines = lines.map(|(place, text)| ChangedLine {
        kind,
        number: place.saturating_add(1),
        text,
    });
    lines.collect()
}
