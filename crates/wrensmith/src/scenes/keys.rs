// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The keys that the engine gets, which fly the camera.

use gpui_kit::{App, PlatformKeyboardLayout};
use wrensmith_link::message::Key;

/// Returns the key as an American keyboard has it in the same place, where that is known.
///
/// NOTE: gpui 0.3.0, `Keystroke`: it has the letter of a key and not its place. Of the keys for flying, only French and
/// Belgian keyboards have some elsewhere, apart from a few that people choose themselves, such as Dvorak.
pub(super) fn key(named: &str, cx: &App) -> Option<Key> {
    key_on(named, cx.keyboard_layout())
}

fn key_on(named: &str, layout: &dyn PlatformKeyboardLayout) -> Option<Key> {
    let named = match named {
        "a" | "q" | "w" | "z" if has_z_for_w(layout) => match named {
            "a" => "q",
            "q" => "a",
            "w" => "z",
            _ => "w",
        },
        named => named,
    };
    Key::of(named)
}

/// Whether the letters of a layout begin with A, Z, E, R, T and Y. The names of macOS are in the language of the person,
/// and its ids are not.
fn has_z_for_w(layout: &dyn PlatformKeyboardLayout) -> bool {
    let id = layout.id();
    is_azerty(id.strip_prefix("com.apple.keylayout.").unwrap_or(id)) || is_azerty(layout.name())
}

fn is_azerty(layout: &str) -> bool {
    let layout = layout.to_lowercase();
    let is_of_there = layout.starts_with("french") || layout.starts_with("belgian");
    let others = ["canad", "swi", "us", "bepo", "bépo", "dvorak", "togo"];
    layout.contains("azerty") || (is_of_there && !others.iter().any(|it| layout.contains(it)))
}

#[cfg(test)]
mod tests {
    use gpui_kit::PlatformKeyboardLayout;
    use wrensmith_link::message::Key;

    use super::{is_azerty, key_on};

    /// The id and the name that a system gives.
    struct Layout(&'static str, &'static str);

    impl PlatformKeyboardLayout for Layout {
        fn id(&self) -> &str {
            self.0
        }

        fn name(&self) -> &str {
            self.1
        }
    }

    #[test]
    fn the_keys_for_flying_follow_their_place() {
        let french = [
            Layout("com.apple.keylayout.French", "Français"),
            Layout("com.apple.keylayout.ABC-AZERTY", "ABC - AZERTY"),
            Layout("0000040C", "French"),
            Layout("French (AZERTY)", "French (AZERTY)"),
        ];
        let swapped = [
            ("z", "w"),
            ("q", "a"),
            ("s", "s"),
            ("d", "d"),
            ("a", "q"),
            ("e", "e"),
            ("w", "z"),
        ];
        for layout in &french {
            for (typed, place) in swapped {
                assert_eq!(
                    key_on(typed, layout),
                    Key::of(place),
                    "{typed} on {}",
                    layout.0
                );
            }
        }
        for layout in [
            Layout("com.apple.keylayout.US", "U.S."),
            Layout("com.apple.keylayout.German", "Deutsch"),
            Layout("00000407", "German"),
        ] {
            for letter in ["w", "a", "s", "d", "q", "e"] {
                assert_eq!(
                    key_on(letter, &layout),
                    Key::of(letter),
                    "{letter} on {}",
                    layout.0
                );
            }
        }
    }

    /// The ids of macOS, and the names of Windows and Linux.
    #[test]
    fn french_and_belgian_keyboards_are_known_by_their_names() {
        for name in [
            "French",
            "French-PC",
            "French-numerical",
            "ABC-AZERTY",
            "Belgian",
            "Belgian (Period)",
            "Belgian French",
            "French (AZERTY)",
            "French (alt.)",
        ] {
            assert!(is_azerty(name), "{name}");
        }
        for name in [
            "U.S.",
            "German",
            "CanadianFrench-PC",
            "SwissFrench",
            "Canadian French",
            "Swiss French",
            "French (Canada)",
            "French (Switzerland)",
            "French (Standard, BÉPO)",
            "French (Dvorak)",
            "French (US)",
        ] {
            assert!(!is_azerty(name), "{name}");
        }
    }
}
