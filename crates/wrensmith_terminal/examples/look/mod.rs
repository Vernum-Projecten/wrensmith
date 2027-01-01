// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The themes, the fonts and the sizes of the app, so that an example looks like the app.

#[path = "../../../wrensmith/src/theme/colours.rs"]
mod colours;
#[expect(
    dead_code,
    reason = "the terminal has no field with a color of its own"
)]
#[path = "../../../wrensmith/src/theme/palette.rs"]
mod palette;

use std::borrow::Cow;

use gpui_kit::component::Theme;
use gpui_kit::{App, Pixels};
use wrensmith_terminal::Preferences;

use palette::Palette;

/// Says how well text stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Contrast {
    Normal,
    Strong,
}

const FONTS: [&[u8]; 6] = [
    include_bytes!("../../../wrensmith/fonts/Inter-Regular.ttf"),
    include_bytes!("../../../wrensmith/fonts/Inter-SemiBold.ttf"),
    include_bytes!("../../../wrensmith/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../../wrensmith/fonts/JetBrainsMono-Bold.ttf"),
    include_bytes!("../../../wrensmith/fonts/JetBrainsMono-Italic.ttf"),
    include_bytes!("../../../wrensmith/fonts/JetBrainsMono-BoldItalic.ttf"),
];

/// Gives the fonts to GPUI. Call it before the first window opens.
pub(crate) fn add_fonts(cx: &App) -> gpui_kit::Result<()> {
    cx.text_system()
        .add_fonts(FONTS.map(Cow::Borrowed).to_vec())
}

/// Shows a theme of the app at a size.
pub(crate) fn show(dark: bool, contrast: Contrast, percent: u16, cx: &mut App) {
    let scale = f32::from(percent) / 100.;
    Theme::update(cx, |theme| {
        colours::apply(Palette::of(dark, contrast == Contrast::Strong), theme);
        theme.font_size = Pixels::from(13. / 0.875 * scale);
        theme.mono_font_size = Pixels::from(13. * scale);
        theme.radius = Pixels::from(4. * scale);
        theme.font_family = "Inter".into();
        theme.mono_font_family = "JetBrains Mono".into();
    });
    let mut preferences = Preferences::of(cx);
    preferences.strong_contrast = contrast == Contrast::Strong;
    preferences.set(cx);
}
