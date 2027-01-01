// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A change as a person reads it before it is written.

use super::TextChange;

/// So many lines stand around a change, so that a person sees where it is.
const AROUND: usize = 2;

impl TextChange {
    /// Returns the change as `git diff` writes it, in one piece with a few lines around it.
    #[must_use]
    pub fn patch(&self) -> String {
        let old: Vec<&str> = self.before.lines().collect();
        let new: Vec<&str> = self.after.lines().collect();
        let first = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let from_the_end = old.iter().rev().zip(new.iter().rev());
        let last = from_the_end.take_while(|(a, b)| a == b).count();
        // A line that is the same from both sides counts once.
        let last = last.min(old.len().min(new.len()).saturating_sub(first));
        let (from, behind) = (first.saturating_sub(AROUND), last.min(AROUND));
        let old_end = old.len().saturating_sub(last);
        let new_end = new.len().saturating_sub(last);
        let part = |lines: &[&str], from: usize, to: usize, sign: &str| {
            let lines = lines.iter().take(to).skip(from);
            let lines = lines.map(|line| [sign, line, "\n"].concat());
            lines.collect::<String>()
        };
        let length = |end: usize| end.saturating_add(behind).saturating_sub(from);
        let file = self.file.to_string_lossy().replace('\\', "/");
        let at = from.saturating_add(1);
        [
            format!("--- a/{file}\n+++ b/{file}\n"),
            format!(
                "@@ -{at},{} +{at},{} @@\n",
                length(old_end),
                length(new_end)
            ),
            part(&old, from, first, " "),
            part(&old, first, old_end, "-"),
            part(&new, first, new_end, "+"),
            part(&old, old_end, old_end.saturating_add(behind), " "),
        ]
        .concat()
    }
}
