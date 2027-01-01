// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A ring of colours that tell things of one kind apart, such as projects.

use gpui_kit::component::{ActiveTheme, oklch};
use gpui_kit::{App, Hsla};

use super::{has_chosen_colours, is_strong};

/// How many colours the ring has. Closer ones look the same.
pub(crate) const TINTS: u8 = 12;

/// One colour of the ring, with the colours of the text on it and of its edge.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tint {
    pub(crate) fill: Hsla,
    pub(crate) text: Hsla,
    pub(crate) edge: Hsla,
}

/// Returns a colour of the ring. It is the same one in every theme of ours, dark enough for white text.
pub(crate) fn tint(place: u8, cx: &App) -> Tint {
    let theme = cx.theme();
    if has_chosen_colours(cx) {
        // A contrast theme of Windows has no other colours than its own.
        return Tint {
            fill: theme.background,
            text: theme.foreground,
            edge: theme.foreground,
        };
    }
    let hue = f32::from(place % TINTS) * (360. / f32::from(TINTS));
    let fill = oklch(0.42, 0.11, hue);
    Tint {
        fill,
        text: oklch(1., 0., 0.),
        edge: if is_strong(cx) { theme.border } else { fill },
    }
}
