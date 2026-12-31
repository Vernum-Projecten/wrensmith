// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ops::Range;
use std::sync::Arc;

use super::lines::Lines;
use crate::screen::Frame;

/// Gives a new screen to Orca in two steps: first without the lines that go, and then with those that come.
///
/// AccessKit compares the two texts from both ends, and tells Orca what lies between as one new text. When the screen
/// scrolls, that is all of it, and Orca reads it out. With the lines at the top gone first, only the new ones are left.
/// <https://docs.rs/accesskit_atspi_common/0.21.2/src/accesskit_atspi_common/adapter.rs.html>
#[derive(Debug, Default)]
pub(super) struct Steps {
    last: Option<Arc<Frame>>,
    /// How many lines the person had sent when the screen was cleared last.
    sent: usize,
}

impl Steps {
    /// Returns the screen to show, which of its lines to leave out, and whether another step follows.
    pub(super) fn next(
        &mut self,
        now: &Arc<Frame>,
        is_recalled: bool,
        sent: usize,
    ) -> (Arc<Frame>, Range<usize>, bool) {
        let last = self.last.replace(Arc::clone(now));
        let whole = (Arc::clone(now), 0..0, false);
        let Some(last) = last.filter(|last| {
            let is_other = last.modes.fills_the_screen() != now.modes.fills_the_screen();
            !is_other && !Arc::ptr_eq(last, now) && last.below == 0 && now.below == 0
        }) else {
            return whole;
        };
        let has_sent = self.sent != sent;
        if last.cleared != now.cleared {
            self.sent = sent;
        }
        let (old, new) = (Lines::of(&last), Lines::of(now));
        let gone = if has_sent && new.was_cleared_since(&old) {
            // The same answer again would be no change.
            0..last.rows.len()
        } else {
            old.that_go(&new, is_recalled)
        };
        if gone.is_empty() {
            whole
        } else {
            (last, gone, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_process::TerminalSize;

    use super::*;
    use crate::look;
    use crate::screen::Screen;

    /// Returns the texts that Orca gets one after the other.
    fn steps(before: &str, more: &str, is_recalled: bool) -> Vec<String> {
        steps_after(before, more, is_recalled, 0)
    }

    fn steps_after(before: &str, more: &str, is_recalled: bool, sent: usize) -> Vec<String> {
        let size = TerminalSize {
            columns: 20,
            lines: 4,
            width: 160,
            height: 64,
        };
        let mut screen = Screen::new(size, look::for_tests());
        let mut steps = Steps::default();
        screen.feed(before.as_bytes());
        steps.next(&Arc::new(screen.frame()), false, 0);
        // The window draws the key before the answer is there.
        let key = Arc::new(screen.frame());
        steps.next(&key, false, sent);
        screen.feed(more.as_bytes());
        let now = Arc::new(screen.frame());
        let mut texts = Vec::new();
        loop {
            let (frame, without, goes_on) = steps.next(&now, is_recalled, sent);
            let rows = frame.rows.iter().enumerate();
            let rows = rows.filter(|(line, _)| !without.contains(line));
            let rows: Vec<String> = rows.map(|(_, row)| row.text().0).collect();
            texts.push(rows.join("|"));
            if !goes_on {
                return texts;
            }
        }
    }

    #[test]
    fn a_screen_that_scrolls_first_loses_its_top() {
        let texts = steps("1\r\n2\r\n3\r\n$ ls", "\r\nfile\r\n$ ", false);
        assert_eq!(texts, ["3|$ ls", "3|$ ls|file|$"]);
        // Nothing stays of this one.
        let texts = steps("1\r\n2\r\n3\r\n$ ls", "\r\na\r\nb\r\nc\r\nd", false);
        assert_eq!(texts, ["a|b|c|d"]);
        assert_eq!(steps("$ l", "s", false), ["$ ls|||"]);
    }

    #[test]
    fn another_command_first_loses_the_old_one() {
        let texts = steps("1\r\n$ git stash", "\r$ git status", true);
        assert_eq!(texts, ["1||", "1|$ git status||"]);
        let texts = steps("1\r\n$ ", "git status", true);
        assert_eq!(texts, ["1|$ git status||"]);
        // A key that writes takes no line away.
        let texts = steps("1\r\n$ git stash", "\r$ git status", false);
        assert_eq!(texts, ["1|$ git status||"]);
    }

    #[test]
    fn a_command_that_clears_the_screen_begins_with_nothing() {
        let (before, more) = ("ok\r\n$ clear;test", "\r\n\x1b[H\x1b[2Jok\r\n$ ");
        assert_eq!(steps_after(before, more, false, 1), ["", "ok|$||"]);
        // A tool that draws all again did it by itself.
        assert_eq!(steps(before, more, false), ["ok|$||"]);
    }
}
