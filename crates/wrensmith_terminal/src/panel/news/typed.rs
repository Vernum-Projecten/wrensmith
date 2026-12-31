// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;
use std::fmt;

use gpui_kit::Keystroke;
use zeroize::Zeroizing;

/// How many lines are remembered. A person does not type further ahead.
const MOST_LINES: usize = 500;

/// Is what the last key did to the line that the person writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Did {
    #[default]
    Write,
    TakeAway,
    /// Only the cursor went elsewhere.
    Move,
    Complete,
    /// The program decides, and can put another command in the line.
    Other,
}

/// Is one line that the person typed, without its spaces, because a program can break it anywhere.
#[derive(Default)]
struct Line {
    /// This can be a password, so it is wiped when it is dropped.
    signs: Zeroizing<String>,
    /// How many bytes of it the program showed.
    shown: usize,
    was_sent: bool,
    /// It was typed before the program asked, so a shell shows it again behind its next prompt.
    comes_again: bool,
}

impl Line {
    fn rest(&self) -> &str {
        self.signs.get(self.shown..).unwrap_or_default()
    }

    fn is_over(&self) -> bool {
        self.was_sent && self.rest().is_empty() && !self.comes_again
    }

    /// Adds signs. A text that grows leaves its old bytes in memory, so they are wiped here.
    fn push(&mut self, text: &str) {
        let length = self.signs.len().saturating_add(text.len());
        if length > self.signs.capacity() {
            let mut larger =
                Zeroizing::new(String::with_capacity(length.saturating_mul(2).max(256)));
            larger.push_str(&self.signs);
            self.signs = larger;
        }
        self.signs
            .extend(text.chars().filter(|sign| !sign.is_whitespace()));
    }

    fn keep(&mut self, length: usize) {
        self.signs = Zeroizing::new(self.signs.get(..length).unwrap_or_default().to_owned());
        self.shown = self.shown.min(length);
    }
}

/// Remembers what the person typed until the program showed it, because a screen reader says each
/// key itself.
///
/// What the program does not show can be a password. It is wiped soon, and nothing says it or
/// writes it down.
#[derive(Default)]
pub(in crate::panel) struct Typed {
    lines: VecDeque<Line>,
    did: Did,
}

/// Tells nothing about the text.
impl fmt::Debug for Typed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Typed").finish_non_exhaustive()
    }
}

impl Typed {
    /// Hears typed or pasted text.
    pub(super) fn write(&mut self, text: &str) {
        self.did = Did::Write;
        for (number, part) in text.split(['\r', '\n']).enumerate() {
            if number > 0 {
                self.send();
            }
            if !part.is_empty() {
                self.current().push(part);
            }
        }
    }

    /// Hears a key that is no text.
    pub(super) fn press(&mut self, key: &Keystroke) {
        let with = key.modifiers.control || key.modifiers.alt;
        self.did = match key.key.as_str() {
            // The system has no name for this key, and the program does not get it.
            "" => return,
            "enter" => {
                self.send();
                Did::Write
            }
            "space" => Did::Write,
            "backspace" if !with => {
                let line = self.current();
                let length = line.signs.char_indices().last().map_or(0, |(at, _)| at);
                line.keep(length);
                Did::TakeAway
            }
            "backspace" | "delete" => Did::TakeAway,
            "h" | "w" | "u" | "k" | "d" if with => Did::TakeAway,
            "left" | "right" | "home" | "end" => Did::Move,
            "a" | "b" | "e" | "f" if with => Did::Move,
            "tab" => Did::Complete,
            _ => Did::Other,
        };
        if self.did == Did::Other {
            self.lines.retain(|line| line.was_sent);
        }
    }

    pub(super) const fn did(&self) -> Did {
        self.did
    }

    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Wipes what the program did not show.
    pub(super) fn forget_the_hidden(&mut self) {
        for line in &mut self.lines {
            line.keep(line.shown);
        }
        self.lines.retain(|line| line.shown > 0 && !line.is_over());
    }

    /// Hears that the program answered, so it has read what was sent before.
    pub(super) fn was_answered(&mut self) {
        self.lines.retain(|line| !line.was_sent || line.comes_again);
    }

    /// Says whether all of this new text is what the person typed.
    pub(super) fn is(&mut self, text: &str) -> bool {
        let text = bare(text);
        let found = self.lines.iter().enumerate().find_map(|(number, line)| {
            let at = line.rest().find(&text)?;
            Some((
                number,
                line.shown.saturating_add(at).saturating_add(text.len()),
            ))
        });
        let Some((number, shown)) = found else {
            return false;
        };
        self.was_shown(number, shown);
        true
    }

    /// Returns where the text of the program begins, when typed text stands before it.
    pub(super) fn end_of(&mut self, text: &str) -> usize {
        let is_loose = self.did == Did::Complete;
        let whole = bare(text);
        let found = self.lines.iter().enumerate().find_map(|(number, line)| {
            let rest = line.rest();
            let end = place_after(text, rest.chars().count());
            let is_it = !rest.is_empty() && whole.starts_with(rest);
            (is_it && (is_loose || is_border(text, end))).then(|| (number, line.signs.len(), end))
        });
        found.map_or(0, |(number, shown, end)| {
            self.was_shown(number, shown);
            end
        })
    }

    /// Returns where typed text begins that ends this line, such as behind a prompt.
    ///
    /// `is_here` says that the cursor stands behind it. Only there can a text be typed in part.
    pub(super) fn start_of(&mut self, text: &str, is_here: bool) -> Option<usize> {
        let whole = bare(text);
        let count = whole.chars().count();
        let found = self.lines.iter().enumerate().find_map(|(number, line)| {
            let starts = |part: &str| {
                let before = count.checked_sub(part.chars().count())?;
                let is_it = !part.is_empty() && whole.ends_with(part);
                // The space behind a prompt belongs to the prompt.
                let start = place_after(text, before);
                (is_it && (before == 0 || is_border(text, start))).then_some((before, start))
            };
            let length = line.signs.len();
            if line.was_sent {
                let (before, start) = starts(&line.signs)?;
                // The answer of a program such as `cat` is no line that comes again.
                let is_again = line.rest().is_empty();
                return (!is_again || before > 0).then_some((number, length, before, start));
            }
            if !is_here {
                return None;
            }
            let ends = line.signs.char_indices().map(|(at, _)| at).skip(1);
            let ends: Vec<usize> = ends.chain([length]).collect();
            ends.into_iter().rev().find_map(|end| {
                let (before, start) = starts(line.signs.get(..end)?)?;
                Some((number, end, before, start))
            })
        });
        let (number, shown, before, start) = found?;
        if let Some(line) = self.lines.get_mut(number) {
            line.comes_again = before == 0;
        }
        self.was_shown(number, shown);
        Some(start)
    }

    fn was_shown(&mut self, number: usize, shown: usize) {
        if let Some(line) = self.lines.get_mut(number) {
            line.shown = line.shown.max(shown);
        }
        let mut place = 0;
        self.lines.retain(|line| {
            let is_before = place < number && line.was_sent && !line.comes_again;
            place = place.saturating_add(1);
            !is_before && !line.is_over()
        });
    }

    fn send(&mut self) {
        self.current().was_sent = true;
        self.lines
            .retain(|line| !line.signs.is_empty() && !line.is_over());
        while self.lines.len() > MOST_LINES {
            self.lines.pop_front();
        }
    }

    /// Returns the line that was not sent yet.
    fn current(&mut self) -> &mut Line {
        match self.lines.pop_back() {
            Some(line) if !line.was_sent => self.lines.push_back_mut(line),
            last => {
                self.lines.extend(last);
                self.lines.push_back_mut(Line::default())
            }
        }
    }
}

/// Returns a text without its spaces.
fn bare(text: &str) -> String {
    text.chars().filter(|sign| !sign.is_whitespace()).collect()
}

/// Returns the place in the text behind so many signs that are no spaces.
fn place_after(text: &str, signs: usize) -> usize {
    if signs == 0 {
        return 0;
    }
    text.char_indices()
        .filter(|(_, sign)| !sign.is_whitespace())
        .nth(signs.saturating_sub(1))
        .map_or(text.len(), |(at, sign)| at.saturating_add(sign.len_utf8()))
}

/// Says whether no word goes on over this place.
fn is_border(text: &str, at: usize) -> bool {
    let (before, after) = text.split_at_checked(at).unwrap_or((text, ""));
    let is_word = |sign: Option<char>| sign.is_some_and(char::is_alphanumeric);
    !(is_word(before.chars().next_back()) && is_word(after.chars().next()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Typed {
        let mut typed = Typed::default();
        typed.write(text);
        typed
    }

    #[test]
    fn a_text_is_found_in_parts_and_once() {
        let mut typed = typed("git status");
        assert!(typed.is("git s") && typed.is("tatus"));
        assert!(!typed.is("status"));
        typed.write("\n");
        assert!(typed.lines.is_empty());
    }

    #[test]
    fn a_word_that_only_begins_like_it_is_not_typed() {
        assert_eq!(typed("y").end_of("yes, done"), 0);
        assert_eq!(typed("y").end_of("y Really?"), 1);
        assert_eq!(typed("ls\n").start_of("all tools", false), None);
        assert_eq!(typed("ls\n").start_of("$ ls", false), Some(1));
    }

    #[test]
    fn a_hidden_text_is_wiped_and_never_told() {
        let mut typed = typed("secret");
        assert!(!format!("{typed:?}").contains("secret"));
        typed.forget_the_hidden();
        assert!(typed.lines.is_empty());

        typed.write("secret\nnext");
        typed.was_answered();
        let left: Vec<&str> = typed.lines.iter().map(|line| line.signs.as_str()).collect();
        assert_eq!(left, ["next"]);
    }

    #[test]
    fn a_key_takes_the_last_sign_away() {
        let mut typed = typed("ab");
        typed.press(&Keystroke::parse("backspace").unwrap());
        typed.write("c");
        assert!(typed.is("ac"));
    }
}
