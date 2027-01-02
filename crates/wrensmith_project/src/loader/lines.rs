// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A change as a person reads it before it is written.

use super::TextChange;
use crate::pairs::pairs;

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
    /// Returns the lines that go and the new ones, with a few lines around each and the heading of its table.
    #[must_use]
    pub fn lines(&self) -> Vec<ChangedLine<'_>> {
        let old: Vec<&str> = self.before.lines().collect();
        let new: Vec<&str> = self.after.lines().collect();
        let mut all = Vec::new();
        let (mut from, mut new_from) = (0, 0);
        let ends = [(old.len(), new.len())];
        for (at, new_at) in pairs(&old, &new).into_iter().chain(ends) {
            all.extend(part(&old, from, at, LineKind::Goes));
            all.extend(part(&new, new_from, new_at, LineKind::New));
            all.extend(part(
                &new,
                new_at,
                new_at.saturating_add(1),
                LineKind::Stays,
            ));
            (from, new_from) = (at.saturating_add(1), new_at.saturating_add(1));
        }
        let changes: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, line)| line.kind != LineKind::Stays)
            .map(|(place, _)| place)
            .collect();
        // A line alone does not say which table it is in.
        let headings: Vec<usize> = changes
            .iter()
            .filter_map(|place| {
                let before = all.get(..*place)?;
                before
                    .iter()
                    .rposition(|line| line.text.trim_start().starts_with('['))
            })
            .collect();
        let is_near = |place: usize| {
            changes
                .iter()
                .any(|change| change.abs_diff(place) <= AROUND)
        };
        let lines = all.into_iter().enumerate();
        let lines = lines.filter(|(place, _)| is_near(*place) || headings.contains(place));
        lines.map(|(_, line)| line).collect()
    }

    /// Returns the lines that are new, without the space around them.
    #[must_use]
    pub fn new_lines(&self) -> Vec<&str> {
        let lines = self.lines().into_iter();
        let new = lines.filter(|line| line.kind == LineKind::New);
        new.map(|line| line.text.trim()).collect()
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
