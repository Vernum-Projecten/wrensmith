// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::VecDeque;
use std::fmt;

use gpui_kit::Keystroke;
use zeroize::Zeroizing;

/// How many lines are remembered. A person does not type further ahead.
const MOST_LINES: usize = 500;
/// How many bytes of one text are remembered. A screen shows less, and it shows the end of a longer one.
const MOST_BYTES: usize = 32 * 1024;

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

/// Is the text of one key or one paste, without its spaces, because a program can break it anywhere.
///
/// It can be a password. It never grows, so it leaves no copy behind, and it is wiped when it is dropped.
struct Piece {
    /// The number of the key.
    key: u64,
    signs: Zeroizing<String>,
}

/// Is how a line that the person typed begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Begins {
    /// Behind the cursor.
    #[default]
    AtTheCursor,
    /// Behind the line before it, from one paste.
    BehindAnother,
    /// Nobody knows, because it was too long to remember.
    Unknown,
}

/// Is one line that the person typed.
#[derive(Default)]
struct Line {
    /// What the program did not show yet.
    hidden: VecDeque<Piece>,
    /// What it did show, sign for sign.
    shown: String,
    was_sent: bool,
    /// It was typed before the program asked, so a shell shows it again behind its next prompt.
    comes_again: bool,
    begins: Begins,
}

impl Line {
    fn is_over(&self) -> bool {
        self.hidden.is_empty() && (self.shown.is_empty() || self.was_sent && !self.comes_again)
    }

    fn hidden(&self, from: usize) -> impl Iterator<Item = char> + '_ {
        let from = from.min(self.hidden.len());
        self.hidden
            .range(from..)
            .flat_map(|piece| piece.signs.chars())
    }

    /// Says whether this is all of the line.
    fn is(&self, text: &str) -> bool {
        self.begins != Begins::Unknown && self.shown.chars().chain(self.hidden(0)).eq(text.chars())
    }

    /// Hears that the program showed so many signs, after the first pieces that it kept hidden.
    fn was_shown(&mut self, from: usize, mut signs: usize, are_stars: bool) {
        self.hidden.drain(..from.min(self.hidden.len()));
        while signs > 0
            && let Some(mut piece) = self.hidden.pop_front()
        {
            let count = piece.signs.chars().count();
            let end = piece.signs.char_indices().nth(signs).map(|(at, _)| at);
            let (now, rest) = piece
                .signs
                .split_at_checked(end.unwrap_or(piece.signs.len()))
                .unwrap_or_default();
            if !are_stars {
                self.shown.push_str(now);
            }
            if !rest.is_empty() {
                piece.signs = Zeroizing::new(rest.to_owned());
                self.hidden.push_front(piece);
            }
            signs = signs.saturating_sub(count);
        }
    }

    fn all_was_shown(&mut self) {
        while let Some(piece) = self.hidden.pop_front() {
            self.shown.push_str(&piece.signs);
        }
    }

    fn take_the_last(&mut self) {
        let Some(mut piece) = self.hidden.pop_back() else {
            self.shown.pop();
            return;
        };
        let length = piece.signs.char_indices().last().map_or(0, |(at, _)| at);
        let left = piece.signs.get(..length).unwrap_or_default().to_owned();
        if !left.is_empty() {
            piece.signs = Zeroizing::new(left);
            self.hidden.push_back(piece);
        }
    }
}

/// Remembers what the person typed until the program showed it, because that is no answer.
///
/// What the program does not show can be a password. It is wiped soon, and nothing says it or
/// writes it down.
#[derive(Default)]
pub(in crate::panel) struct Typed {
    lines: VecDeque<Line>,
    did: Did,
    keys: u64,
    /// How many lines the person sent.
    sent: usize,
}

/// Tells nothing about the text.
impl fmt::Debug for Typed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Typed").finish_non_exhaustive()
    }
}

impl Typed {
    /// Hears typed or pasted text, and returns the number of the key.
    pub(super) fn write(&mut self, text: &str) -> u64 {
        self.did = Did::Write;
        self.keys = self.keys.saturating_add(1);
        let is_cut = text.len() > MOST_BYTES;
        let start = text.ceil_char_boundary(text.len().saturating_sub(MOST_BYTES));
        let end = text.get(start..).unwrap_or_default();
        if is_cut {
            // The screen can only show the end of this, and nothing from before it.
            self.lines.clear();
        }
        for (number, part) in end.split(['\r', '\n']).enumerate() {
            if number > 0 {
                self.send();
            }
            let mut signs = Zeroizing::new(String::with_capacity(part.len()));
            signs.extend(part.chars().filter(|sign| !sign.is_whitespace()));
            if signs.is_empty() {
                continue;
            }
            let key = self.keys;
            let line = self.current();
            if number > 0 {
                line.begins = Begins::BehindAnother;
            } else if is_cut {
                line.begins = Begins::Unknown;
            }
            line.hidden.push_back(Piece { key, signs });
        }
        self.keys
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
                self.current().take_the_last();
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

    /// Returns how many lines the person sent.
    pub(super) const fn sent(&self) -> usize {
        self.sent
    }

    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }

    /// Wipes what the program did not show, up to the key with this number.
    pub(super) fn forget_the_hidden(&mut self, key: u64) {
        for line in &mut self.lines {
            line.hidden.retain(|piece| piece.key > key);
        }
        self.lines.retain(|line| !line.is_over());
    }

    /// Hears that the program answered, so it has read what was sent before.
    pub(super) fn was_answered(&mut self) {
        for line in self.lines.iter_mut().filter(|line| line.was_sent) {
            line.hidden.clear();
        }
        self.lines.retain(|line| !line.is_over());
    }

    /// Returns how many bytes of a text behind the cursor are what the person typed there.
    ///
    /// `cursor` is where the cursor stands in it now. `is_first` says that nothing stands before it in its line.
    pub(super) fn shown_at(
        &mut self,
        text: &str,
        cursor: Option<usize>,
        is_first: bool,
    ) -> Option<usize> {
        let is_loose = self.did == Did::Complete;
        let all = self.lines.iter().enumerate();
        let mut pieces =
            all.flat_map(|(line, it)| (0..it.hidden.len()).map(move |piece| (line, piece)));
        let found = pieces.find_map(|(number, piece)| {
            let line = self.lines.get(number)?;
            let (signs, end, is_all, are_stars) = same(line.hidden(piece), text);
            let rest = text.get(end..)?;
            let is_blank = |text: Option<&str>| text.is_some_and(|text| text.trim().is_empty());
            let is_here = is_blank(cursor.and_then(|at| text.get(end..at)));
            // The program can answer in the same line, and with a word that only begins like it.
            let is_answered = is_all && (number, piece) == (0, 0);
            let is_it = is_here
                || rest.trim().is_empty()
                || is_answered && (is_loose || is_border(text, end));
            (signs > 0 && is_it).then_some((number, piece, signs, end, are_stars))
        });
        let (number, piece, signs, end, are_stars) = found?;
        // Those before it were read, and not shown.
        self.lines.drain(..number);
        if let Some(line) = self.lines.front_mut() {
            line.was_shown(piece, signs, are_stars);
            line.comes_again |= is_first && !are_stars;
        }
        self.lines.retain(|line| !line.is_over());
        Some(end)
    }

    /// Says whether text that a program put into the line of the cursor is the last that the person typed.
    ///
    /// Some shells write the whole line again for a key, so the program can have shown a part of it before.
    pub(super) fn is_written_again(&mut self, text: &str) -> bool {
        let text = Zeroizing::new(bare(text));
        if text.is_empty() {
            return false;
        }
        let found = self.lines.iter().position(|line| {
            let length = line.hidden.iter().map(|piece| piece.signs.len()).sum();
            // It never grows, so it leaves no copy behind.
            let mut all = Zeroizing::new(String::with_capacity(
                line.shown.len().saturating_add(length),
            ));
            all.push_str(&line.shown);
            for piece in &line.hidden {
                all.push_str(&piece.signs);
            }
            all.ends_with(text.as_str())
        });
        let Some(number) = found else {
            return false;
        };
        self.lines.drain(..number);
        if let Some(line) = self.lines.front_mut() {
            line.all_was_shown();
        }
        self.lines.retain(|line| !line.is_over());
        true
    }

    /// Says whether this is a line that the person typed, such as one that a shell shows again.
    pub(super) fn is_shown_again(&mut self, text: &str) -> bool {
        let text = bare(text);
        let mut all = self.lines.iter().enumerate();
        let found = all.find_map(|(number, line)| {
            // Keys before it can be ones that the program did not show, such as `j` in `less`.
            let mut pieces = 0..line.hidden.len();
            let is_end = |piece: &usize| line.hidden(*piece).eq(text.chars());
            let piece = if line.is(&text) {
                Some(0)
            } else {
                pieces.find(is_end)
            };
            piece.map(|piece| (number, piece))
        });
        let Some((number, piece)) = found else {
            return false;
        };
        self.lines.drain(..number);
        if let Some(line) = self.lines.front_mut() {
            line.was_shown(piece, usize::MAX, false);
            line.comes_again = false;
        }
        self.lines.retain(|line| !line.is_over());
        true
    }

    /// Returns where one of several pasted lines begins in a line of the screen, behind what the program puts there.
    pub(super) fn shown_at_the_end(&mut self, text: &str) -> Option<usize> {
        let whole = bare(text);
        let mut all = self.lines.iter().enumerate();
        let (number, start) = all.find_map(|(number, line)| {
            let [piece] = line.hidden.as_slices().0 else {
                return None;
            };
            let before = whole.strip_suffix(piece.signs.as_str())?;
            let start = place_after(text, before.chars().count());
            let is_it = line.begins == Begins::BehindAnother
                && (before.is_empty() || is_border(text, start));
            is_it.then_some((number, start))
        })?;
        self.lines.drain(..number);
        if let Some(line) = self.lines.front_mut() {
            line.all_was_shown();
        }
        self.lines.retain(|line| !line.is_over());
        Some(start)
    }

    /// Says whether this is a part of a line that is longer than the screen.
    pub(super) fn is_part_of_a_long_one(&mut self, text: &str) -> bool {
        let text = bare(text);
        let all = &mut self.lines.iter_mut();
        let found = all.find_map(|line| {
            let mut pieces = line.hidden.iter().enumerate();
            let piece = pieces.find_map(|(number, piece)| {
                let at = piece.signs.find(&text)?;
                let end = at.saturating_add(text.len());
                Some((number, piece.signs.get(..end)?.chars().count()))
            });
            (piece.is_some() || line.begins == Begins::Unknown).then_some((line, piece))
        });
        let Some((line, piece)) = found else {
            return false;
        };
        if let Some((piece, signs)) = piece {
            line.was_shown(piece, signs, false);
        }
        self.lines.retain(|line| !line.is_over());
        true
    }

    fn send(&mut self) {
        self.sent = self.sent.saturating_add(1);
        self.current().was_sent = true;
        self.lines.retain(|line| !line.is_over());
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

    #[cfg(test)]
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Returns what is remembered and was not shown.
    #[cfg(test)]
    pub(super) fn all_hidden(&self) -> String {
        self.lines.iter().flat_map(|line| line.hidden(0)).collect()
    }
}

/// Compares typed signs with a text of the screen. Returns how many are the same, the end of them in the text,
/// whether it was all of them, and whether the program showed stars in their place.
fn same(mut signs: impl Iterator<Item = char>, text: &str) -> (usize, usize, bool, bool) {
    let (mut count, mut end, mut are_stars) = (0_usize, 0, false);
    let mut next = signs.next();
    for (at, seen) in text
        .char_indices()
        .filter(|(_, sign)| !sign.is_whitespace())
    {
        match next {
            Some(sign) if sign == seen || is_star(seen) => are_stars |= sign != seen,
            _ => break,
        }
        count = count.saturating_add(1);
        end = at.saturating_add(seen.len_utf8());
        next = signs.next();
    }
    (count, end, next.is_none(), are_stars)
}

/// Says whether programs show this sign in place of each one of a password.
pub(super) const fn is_star(sign: char) -> bool {
    matches!(sign, '*' | '•' | '●')
}

/// Returns a text without its spaces.
pub(super) fn bare(text: &str) -> String {
    text.chars().filter(|sign| !sign.is_whitespace()).collect()
}

/// Returns the place in the text behind so many signs that are no spaces.
pub(super) fn place_after(text: &str, signs: usize) -> usize {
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
        for sign in text.chars() {
            typed.write(&sign.to_string());
        }
        typed
    }

    #[test]
    fn a_text_is_found_in_parts_and_once() {
        let mut typed = typed("git status");
        assert_eq!(typed.shown_at("git s", Some(5), false), Some(5));
        assert_eq!(typed.shown_at("tatus", Some(5), false), Some(5));
        assert_eq!(typed.shown_at("status", Some(6), false), None);
        typed.write("\n");
        assert!(typed.is_empty());
    }

    #[test]
    fn a_word_that_only_begins_like_it_is_not_typed() {
        assert_eq!(typed("y").shown_at("yes, done", Some(9), false), None);
        assert_eq!(typed("y").shown_at("y Really?", Some(9), false), Some(1));
        // Here the shell suggests the rest behind the cursor.
        assert_eq!(typed("y").shown_at("yes, done", Some(1), false), Some(1));
    }

    #[test]
    fn a_hidden_text_is_wiped_by_its_age_and_never_told() {
        let mut typed = Typed::default();
        let old = typed.write("secret");
        typed.write("new");
        assert!(!format!("{typed:?}").contains("secret"));
        typed.forget_the_hidden(old);
        assert_eq!(typed.all_hidden(), "new");
        typed.write("er\nnext");
        typed.was_answered();
        assert_eq!(typed.all_hidden(), "next");
    }

    #[test]
    fn a_text_in_memory_never_grows() {
        let mut typed = typed("secret");
        let pieces = |typed: &Typed| -> Vec<usize> {
            let lines = typed.lines.iter().flat_map(|line| &line.hidden);
            lines.map(|piece| piece.signs.len()).collect()
        };
        assert_eq!(pieces(&typed), [1; 6]);
        typed.press(&Keystroke::parse("backspace").unwrap());
        typed.write("more");
        assert_eq!(pieces(&typed), [1, 1, 1, 1, 1, 4]);
    }

    #[test]
    fn a_huge_text_is_only_remembered_at_its_end() {
        let mut typed = Typed::default();
        typed.write("before");
        typed.write(&format!("{}end", "ab,".repeat(1_000_000)));
        assert!(typed.all_hidden().len() <= MOST_BYTES);
        assert!(typed.is_part_of_a_long_one("ab, ab, end"));
        assert!(typed.is_part_of_a_long_one("anything while it still comes"));
        typed.write(&"line\n".repeat(100_000));
        assert!(typed.lines.len() <= MOST_LINES);
    }

    #[test]
    fn a_key_takes_the_last_sign_away() {
        let mut typed = typed("ab");
        typed.press(&Keystroke::parse("backspace").unwrap());
        typed.write("c");
        assert_eq!(typed.all_hidden(), "ac");
    }
}
