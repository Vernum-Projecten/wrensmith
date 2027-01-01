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
    let named = match named {
        "a" | "q" | "w" | "z" if has_z_for_w(cx.keyboard_layout()) => match named {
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
    use super::is_azerty;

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
