// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colour of each family of files and things.

use gpui_kit::component::ActiveTheme;
use gpui_kit::{App, Hsla};

use super::colours::colour;
use super::is_strong;
use super::palette::Kinds;

/// Files and things that belong together. `crate::kinds` says which.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Family {
    Folders,
    Lights,
    /// Cameras, the sky, pictures and films.
    Seen,
    /// Sounds.
    Heard,
    /// Scenes and models.
    Scenes,
    /// Rust, and what the code of the game makes.
    Code,
    /// Materials, effects and animation.
    Looks,
    Others,
}

impl Family {
    /// Returns its colour. Nothing in a strong contrast, where an icon has the colour of the text beside it.
    pub(crate) fn colour(self, cx: &App) -> Option<Hsla> {
        let theme = cx.theme();
        if is_strong(cx) {
            return None;
        }
        let kinds = Kinds::of(theme.mode.is_dark());
        Some(colour(match self {
            Self::Folders => kinds.folders,
            Self::Lights => kinds.lights,
            Self::Seen => kinds.seen,
            Self::Heard => kinds.heard,
            Self::Scenes => kinds.scenes,
            Self::Code => kinds.code,
            Self::Looks => kinds.looks,
            Self::Others => return Some(theme.muted_foreground),
        }))
    }
}
