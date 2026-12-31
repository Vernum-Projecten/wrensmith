// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a new version changed, as the window shows it. The text comes from our signed file, and still it cannot
//! hold up the window or show something else than it says.

use gpui_kit::SharedString;
use wrensmith_update::{Offer, Version};

/// So many bytes of text are shown for all versions together. More would hold the window for a moment.
const MOST: usize = 64 * 1024;

pub(super) struct Notes {
    /// The newest version first.
    pub(super) all: Vec<Note>,
    /// There is more on the page with the releases.
    pub(super) are_cut: bool,
}

/// What one version changed.
pub(super) struct Note {
    pub(super) version: Version,
    pub(super) heading: SharedString,
    pub(super) text: SharedString,
}

impl Notes {
    pub(super) fn of(offer: &Offer) -> Self {
        let mut room = MOST;
        let mut notes = Self {
            all: Vec::new(),
            are_cut: false,
        };
        for change in &offer.changes {
            let heading = start_of(&change.heading, room);
            room = room.saturating_sub(heading.len());
            let text = start_of(&change.text, room);
            room = room.saturating_sub(text.len());
            notes.are_cut = heading.len() < change.heading.len() || text.len() < change.text.len();
            if notes.are_cut && text.is_empty() {
                break;
            }
            notes.all.push(Note {
                version: change.version.clone(),
                heading: without_turns(heading).into(),
                text: without_turns(text).into(),
            });
            if notes.are_cut {
                break;
            }
        }
        notes
    }
}

/// Returns the whole lines at the start that fit.
fn start_of(text: &str, room: usize) -> &str {
    if text.len() <= room {
        return text;
    }
    let fits = text.floor_char_boundary(room);
    let start = text.get(..fits).unwrap_or_default();
    start
        .rfind('\n')
        .and_then(|end| text.get(..end))
        .unwrap_or_default()
}

/// Leaves out the signs that turn the direction of a text. With them a word or an address can look like another
/// one: <https://www.unicode.org/reports/tr9/#Directional_Formatting_Characters>
fn without_turns(text: &str) -> String {
    let turns = |sign: &char| matches!(sign, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    text.chars().filter(|sign| !turns(sign)).collect()
}

#[cfg(test)]
mod tests {
    use wrensmith_update::Change;

    use super::*;
    use crate::updates::words::tests::offer;

    fn notes(texts: &[&str]) -> Notes {
        let changes = texts.iter().map(|text| Change {
            version: Version::new(0, 3, 0),
            heading: "today".to_owned(),
            text: (*text).to_owned(),
        });
        Notes::of(&Offer {
            changes: changes.collect(),
            ..offer()
        })
    }

    #[test]
    fn signs_that_turn_the_text_are_left_out() {
        let notes = notes(&["a\u{202e}b\u{2066}c\u{200f} שלום\n"]);
        assert_eq!(notes.all[0].text, "abc שלום\n");
        assert!(!notes.are_cut);
    }

    #[test]
    fn long_notes_end_after_a_whole_line() {
        let line = "- Ein Wort über alles.\n";
        let long = line.repeat(MOST.div_ceil(line.len()) + 1);
        let shown = notes(&["short", &long, "never seen"]);
        assert!(shown.are_cut);
        assert_eq!(shown.all.len(), 2);
        let text = &shown.all[1].text;
        assert!(
            text.len() < MOST && text.len() > MOST - 100,
            "{}",
            text.len()
        );
        assert!(text.ends_with("alles."));
        // One line without an end shows nothing of it.
        let shown = notes(&[&"x".repeat(MOST + 1)]);
        assert!(shown.are_cut && shown.all.is_empty());
    }
}
