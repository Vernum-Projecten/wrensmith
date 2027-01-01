// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The small sign of a project: one or two letters on a colour, so that a person finds it without reading.

use gpui_kit::base::{Avatar, AvatarFallback};
use gpui_kit::component::ActiveTheme;
use gpui_kit::{App, FontWeight, IntoElement, ParentElement, Rems, SharedString, Styled};

use crate::theme::{TINTS, tint};

/// The sign of one project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Badge {
    letters: SharedString,
    /// Its place in the ring of colours.
    tint: u8,
}

impl Badge {
    /// Makes the sign from what people call the game, and from its package. The colour comes from the package, so it
    /// stays when a person gives the game another name.
    pub(crate) fn of(title: &str, package: &str) -> Self {
        let of_title = letters(title);
        let letters = if of_title.is_empty() {
            letters(package)
        } else {
            of_title
        };
        Self {
            letters: letters.into(),
            tint: place(package),
        }
    }

    /// Draws it. The name stands beside it, so a screen reader hears nothing of it.
    pub(crate) fn draw(&self, size: Rems, cx: &App) -> impl IntoElement + use<> {
        let tint = tint(self.tint, cx);
        Avatar::new().size(size).flex_shrink_0().fallback(
            AvatarFallback::new()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(tint.edge)
                .bg(tint.fill)
                .text_color(tint.text)
                .text_size(size * 0.5)
                .line_height(size * 0.6)
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.letters.clone()),
        )
    }
}

/// Returns the first letters of the first two words, such as `CL` for "Creature Lab" and for `creature-lab`.
fn letters(name: &str) -> String {
    let words = name.split(|sign: char| !sign.is_alphanumeric());
    let first = words.filter_map(|word| word.chars().next());
    // Some letters become two when they are large.
    let large = first.filter_map(|letter| letter.to_uppercase().next());
    large.take(2).collect()
}

/// Returns a place in the ring that is the same on every computer and in every version of the app.
fn place(package: &str) -> u8 {
    // FNV-1a: <https://www.rfc-editor.org/rfc/rfc9923>
    let hash = package.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    u8::try_from(hash % u32::from(TINTS)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{Badge, place};

    #[test]
    fn the_letters_are_those_of_the_first_two_words() {
        for (title, letters) in [
            ("evolution", "E"),
            ("Creature Lab", "CL"),
            ("creature-lab", "CL"),
            ("The Very Long Voyage", "TV"),
            ("  “Big” Farm", "BF"),
            ("2048", "2"),
            ("été à ßylt", "ÉÀ"),
            ("生き物", "生"),
            ("?!", "TG"),
        ] {
            assert_eq!(Badge::of(title, "the-game").letters, letters, "{title}");
        }
    }

    /// The numbers are in no file, so another way to count would give people other colours after an update.
    #[test]
    fn a_project_keeps_its_colour() {
        let places = ["evolution", "creature-lab", "little-world"].map(place);
        assert_eq!(places, [6, 2, 0]);
        let (old, new) = (Badge::of("Herd", "herd"), Badge::of("Big Herd", "herd"));
        assert_eq!(old.tint, new.tint);
        assert_ne!(old.letters, new.letters);
    }
}
