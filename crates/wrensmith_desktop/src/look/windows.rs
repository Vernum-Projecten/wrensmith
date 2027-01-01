// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;

use wrensmith_windows::{WindowsLook, WindowsLookChanges, windows_look};

use super::{Brightness, ChosenColours, Contrast, SystemLook};

pub(super) type Held = WindowsLookChanges;

pub(super) fn at_once() -> Option<SystemLook> {
    windows_look()
        .inspect_err(|error| tracing::warn!(%error, "Windows does not say how it looks"))
        .map(Into::into)
        .ok()
}

pub(super) fn follow(tell: impl Fn(SystemLook) + Send + Sync + 'static) -> io::Result<Held> {
    WindowsLookChanges::hear(move || {
        if let Some(look) = at_once() {
            tell(look);
        }
    })
}

impl From<WindowsLook> for SystemLook {
    fn from(look: WindowsLook) -> Self {
        let contrast = look.contrast.map_or(Contrast::Normal, |theirs| {
            Contrast::Chosen(ChosenColours {
                background: theirs.background,
                text: theirs.text,
                link: theirs.link,
                disabled: theirs.disabled,
                selection: theirs.selection,
                selected_text: theirs.selected_text,
                button: theirs.button,
                button_text: theirs.button_text,
            })
        });
        Self {
            contrast,
            brightness: Some(if look.is_dark {
                Brightness::Dark
            } else {
                Brightness::Light
            }),
            text_size: Some(single(look.text_size)),
            motion: None,
        }
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the size is from 1 to 2.25, and the standard library has no other way"
)]
const fn single(size: f64) -> f32 {
    size as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_knows_all_but_motion() {
        let look = at_once().expect("an answer");
        assert_ne!(look.contrast, Contrast::Unknown);
        assert!(look.brightness.is_some() && look.text_size.is_some());
        assert_eq!(look.motion, None);
        let _following = follow(|_look| {}).expect("a listener");
    }
}
