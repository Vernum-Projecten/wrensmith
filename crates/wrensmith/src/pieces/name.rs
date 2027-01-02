// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A long name in the room that there is.

use gpui_kit::{Pixels, SharedString, Window, rems};
use unicode_segmentation::UnicodeSegmentation;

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
    let halves = halves_of(name);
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
    /// So many letters stay at the end, which has room for most endings and a number before them. Fewer stay when the
    /// letters are wide, such as Japanese ones.
    const END: usize = 8;
    if fits(name) {
        return Lines::whole(name.to_owned());
    }
    let halves = halves_of(name);
    let first = halves.get(1).map_or("", |it| it.0);
    let ends = halves.iter().rev().take(END).rev().map(|it| it.1);
    let after = ends.into_iter().find(|end| fits(&format!("{first}…{end}")));
    let after = after.unwrap_or_default();
    let starts = halves.partition_point(|(start, _)| fits(&format!("{start}…{after}")));
    let before = halves.get(starts.saturating_sub(1)).map_or("", |it| it.0);
    Lines {
        text: format!("{before}…{after}").into(),
        is_cut: true,
    }
}

/// Returns what is before and after each letter. What a person sees as one can have several signs.
fn halves_of(name: &str) -> Vec<(&str, &str)> {
    let letters = name.grapheme_indices(true);
    letters
        .filter_map(|(at, _)| name.split_at_checked(at))
        .collect()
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
        // Wide letters leave room for fewer at the end.
        let wide = in_one_line("あいうえおかきくけこさしす", &|part| {
            part.chars().count() <= 6
        });
        assert_eq!(&*wide.text, "あ…こさしす");
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        let cut = in_one_line(&family.repeat(9), &|part| part.chars().count() <= 21);
        assert_eq!(&*cut.text, format!("{family}…{}", family.repeat(3)));
    }
}
