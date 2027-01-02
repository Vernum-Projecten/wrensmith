// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finding a command by a part of its name.
//!
//! The list of GPUI Kit finds only a text that stands in the name exactly as it was typed.
//! A person who types two words in another order, or one wrong letter, would find nothing.

/// The words of a command, prepared for searching.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Words {
    name: String,
    place: String,
}

/// How well a word fits. A lower value is better.
const NAME_STARTS: u32 = 0;
const WORD_STARTS: u32 = 1;
const INSIDE: u32 = 2;
const PLACE: u32 = 3;

/// A shorter word with a mistake in it could be nearly anything.
const LONG_ENOUGH: usize = 4;

impl Words {
    pub(crate) fn new(name: &str, place: &str) -> Self {
        Self {
            name: name.to_lowercase(),
            place: place.to_lowercase(),
        }
    }

    /// Returns how well everything that was typed fits, or nothing when a word is missing.
    fn fit(&self, typed: &[String]) -> Option<u32> {
        typed.iter().map(|word| self.fit_word(word)).sum()
    }

    fn fit_word(&self, word: &str) -> Option<u32> {
        if self.name.starts_with(word) {
            Some(NAME_STARTS)
        } else if words(&self.name).any(|own| own.starts_with(word)) {
            Some(WORD_STARTS)
        } else if self.name.contains(word) {
            Some(INSIDE)
        } else if self.place.starts_with(word) {
            Some(PLACE)
        } else {
            None
        }
    }

    /// Whether no word that was typed stands only in the middle of another one.
    pub(crate) fn starts(&self, typed: &str) -> bool {
        let typed = typed.to_lowercase();
        words(&typed).all(|word| self.fit_word(word).is_some_and(|fit| fit != INSIDE))
    }

    /// Whether every word is in the name with at most one wrong letter.
    fn nearly(&self, typed: &[String]) -> bool {
        typed.iter().all(|word| {
            self.fit_word(word).is_some() || words(&self.name).any(|own| nearly_starts(own, word))
        })
    }
}

/// Returns the commands that fit, with the best ones first and otherwise in their own order.
///
/// Wrong letters are forgiven only when nothing fits as it was typed.
pub(crate) fn find<'a>(
    commands: impl Iterator<Item = &'a Words> + Clone,
    typed: &str,
) -> Vec<usize> {
    let typed = typed.to_lowercase();
    let typed: Vec<_> = words(&typed).map(str::to_owned).collect();
    let mut found: Vec<_> = commands
        .clone()
        .enumerate()
        .filter_map(|(index, words)| Some((words.fit(&typed)?, index)))
        .collect();
    found.sort_unstable();
    if found.is_empty() {
        let nearly = commands.enumerate().filter(|(_, it)| it.nearly(&typed));
        return nearly.map(|(index, _)| index).collect();
    }
    found.into_iter().map(|(_, index)| index).collect()
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

/// Whether `typed` is the start of `word`, with one letter wrong, missing, too many, or two
/// letters in the other order.
fn nearly_starts(word: &str, typed: &str) -> bool {
    let typed: Vec<_> = typed.chars().collect();
    if typed.len() < LONG_ENOUGH {
        return false;
    }
    let word: Vec<_> = word.chars().collect();
    let same = word.iter().zip(&typed).take_while(|(a, b)| a == b).count();
    let word = |from: usize| word.get(from..).unwrap_or_default();
    let typed = |from: usize| typed.get(from..).unwrap_or_default();
    let one_wrong = word(same + 1).starts_with(typed(same + 1)) && !word(same).is_empty();
    let one_missing = word(same + 1).starts_with(typed(same));
    let one_too_many = word(same).starts_with(typed(same + 1));
    let two_swapped = matches!(
        (word(same), typed(same)),
        ([a, b, ..], [c, d, ..]) if a == d && b == c
    ) && word(same + 2).starts_with(typed(same + 2));
    one_wrong || one_missing || one_too_many || two_swapped
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Words, find, nearly_starts};

    fn found(typed: &str) -> Vec<&'static str> {
        let commands = [
            ("Close window", "File"),
            ("Larger", "View"),
            ("Strong contrast", "View"),
            ("Full screen", "Window"),
            ("Report a problem…", "Help"),
            ("Écran suivant", "Window"),
        ];
        let words = commands.map(|(name, place)| Words::new(name, place));
        let found = find(words.iter(), typed);
        found.into_iter().map(|index| commands[index].0).collect()
    }

    #[test]
    fn a_command_is_found_by_any_of_its_words_in_any_order() {
        assert_eq!(found("").len(), 6);
        assert_eq!(found("   ").len(), 6);
        assert_eq!(found("contrast"), ["Strong contrast"]);
        assert_eq!(found("WINDOW close"), ["Close window"]);
        assert_eq!(found("creen"), ["Full screen"]);
        assert_eq!(found("écran"), ["Écran suivant"]);
        assert_eq!(found("problem…"), ["Report a problem…"]);
    }

    #[test]
    fn the_name_counts_more_than_the_menu() {
        assert_eq!(
            found("wind"),
            ["Close window", "Full screen", "Écran suivant"]
        );
        assert_eq!(found("view"), ["Larger", "Strong contrast"]);
    }

    #[test]
    fn one_wrong_letter_is_forgiven_when_nothing_else_fits() {
        for typed in ["contast", "contrrast", "contrsat", "comtrast", "vontrast"] {
            assert_eq!(found(typed), ["Strong contrast"], "{typed}");
        }
        assert_eq!(found("strnog contrast"), ["Strong contrast"]);
        assert_eq!(found("lrg"), [""; 0]);
        assert_eq!(found("cmotrsat"), [""; 0]);
    }

    #[test]
    fn a_word_that_only_starts_like_it_is_not_nearly_the_same() {
        assert!(nearly_starts("window", "wimd"));
        assert!(!nearly_starts("window", "wimm"));
        assert!(!nearly_starts("win", "winter"));
    }

    proptest! {
        #[test]
        fn no_text_breaks_the_search(typed in ".*", name in ".*") {
            let words = [Words::new(&name, "View")];
            prop_assert!(find(words.iter(), &typed).len() <= 1);
        }
    }
}
