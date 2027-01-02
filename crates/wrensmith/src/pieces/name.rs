// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A long name in the room that there is.

use gpui_kit::{Pixels, SharedString, Window, rems};

use crate::theme::TEXT_SM;

/// Makes at most two lines of a name, and keeps its ending. Left to itself the text breaks anywhere.
pub(crate) fn in_two_lines(name: &str, fits: &dyn Fn(&str) -> bool) -> Lines {
    if fits(name) {
        return Lines::whole(name.to_owned());
    }
    let between_words = name
        .match_indices([' ', '_', '-'])
        .map(|(at, sign)| at + sign.len());
    let breaks = between_words.rev().chain(name.rfind('.'));
    for at in breaks {
        let (first, second) = name.split_at(at);
        if !first.is_empty() && fits(first.trim_end()) && fits(second) {
            return Lines::whole(format!("{}\n{second}", first.trim_end()));
        }
    }
    // A longer piece is never narrower, so a few looks find the end of the first line and the start of the second.
    let halves = name
        .char_indices()
        .filter_map(|(at, _)| name.split_at_checked(at));
    let halves: Vec<_> = halves.collect();
    let end = halves.partition_point(|(before, _)| fits(before));
    let first = halves.get(end.saturating_sub(1)).map_or("", |it| it.0);
    let start = halves.partition_point(|(_, after)| !fits(&format!("…{after}")));
    let second = halves.get(start).map_or("", |it| it.1);
    Lines {
        text: format!("{first}\n…{second}").into(),
        is_cut: true,
    }
}

/// Shortens a name that is too long in its middle, so that its ending stays.
pub(crate) fn in_one_line(name: &str, fits: &dyn Fn(&str) -> bool) -> Lines {
    /// So many signs stay at the end, which has room for most endings and a number before them.
    const END: usize = 8;
    if fits(name) {
        return Lines::whole(name.to_owned());
    }
    let (start, _) = name
        .char_indices()
        .rev()
        .take(END)
        .last()
        .unwrap_or_default();
    let (before, after) = name.split_at(start);
    let starts: Vec<_> = before
        .char_indices()
        .filter_map(|(at, _)| before.get(..at))
        .collect();
    let some = starts.partition_point(|start| fits(&format!("{start}…{after}")));
    let before = starts.get(some.saturating_sub(1)).unwrap_or(&"");
    Lines {
        text: format!("{before}…{after}").into(),
        is_cut: true,
    }
}

/// A name in at most two lines.
pub(crate) struct Lines {
    pub(crate) text: SharedString,
    /// Whether a part is missing, which the tip then has.
    pub(crate) is_cut: bool,
}

impl Lines {
    fn whole(text: String) -> Self {
        Self {
            text: text.into(),
            is_cut: false,
        }
    }
}

/// How wide a name is, in the usual text of a part.
pub(crate) fn width_of(name: &str, window: &Window) -> Pixels {
    let style = window.text_style();
    let size = rems(TEXT_SM).to_pixels(window.rem_size());
    let run = style.to_run(name.len());
    let text = window.text_system();
    text.layout_line(name, size, &[run], None).width
}

#[cfg(test)]
mod tests {
    use super::{in_one_line, in_two_lines};

    #[test]
    fn a_long_name_breaks_between_its_words_and_keeps_its_ending() {
        let lines = |name: &str| {
            let lines = in_two_lines(name, &|part| part.chars().count() <= 14);
            (lines.text.to_string(), lines.is_cut)
        };
        let whole = |text: &str| (text.to_owned(), false);
        assert_eq!(lines("forager.glb"), whole("forager.glb"));
        assert_eq!(lines("fast_creature.glb"), whole("fast_\ncreature.glb"));
        assert_eq!(lines("Old map 2 July.png"), whole("Old map 2\nJuly.png"));
        assert_eq!(lines("abcdefghijklm.glb"), whole("abcdefghijklm\n.glb"));
        let long = lines("a_picture_of_the_whole_wide_island.png");
        assert_eq!(long, ("a_picture_of_t\n…de_island.png".to_owned(), true));
        let strange = lines("ééééééééééééééééééééééééééééééééé");
        assert_eq!(strange.0, "éééééééééééééé\n…ééééééééééééé");
    }

    #[test]
    fn a_long_name_in_one_line_keeps_its_start_and_its_ending() {
        let line = |name: &str| {
            let line = in_one_line(name, &|part| part.chars().count() <= 14);
            (line.text.to_string(), line.is_cut)
        };
        assert_eq!(line("forager.glb"), ("forager.glb".to_owned(), false));
        let long = line("fast_creature_02.glb");
        assert_eq!(long, ("fast_…e_02.glb".to_owned(), true));
        assert_eq!(line(&"é".repeat(20)).0.chars().count(), 14);
    }
}
