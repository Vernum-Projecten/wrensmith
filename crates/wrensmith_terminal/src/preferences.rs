// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::{App, Global};

/// Holds what a person chose about every terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Preferences {
    /// Text has to stand out more, as in the themes with strong contrast.
    pub strong_contrast: bool,
    /// Option sends a key to the program and writes no signs, on macOS. Other systems always do
    /// that with Alt.
    pub option_is_a_key: bool,
}

impl Global for Preferences {}

impl Preferences {
    /// Uses these for every terminal from now on, also for the open ones.
    pub fn set(self, cx: &mut App) {
        cx.set_global(self);
        cx.refresh_windows();
    }

    /// Returns what is chosen now.
    #[must_use]
    pub fn of(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    /// Returns the contrast between text and what lies behind it.
    /// <https://www.w3.org/TR/WCAG22/#contrast-minimum>
    pub(crate) fn least_contrast(self) -> f32 {
        if self.strong_contrast { 7. } else { 4.5 }
    }

    pub(crate) fn option_types(self) -> bool {
        cfg!(target_os = "macos") && !self.option_is_a_key
    }
}
