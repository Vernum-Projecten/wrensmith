// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::vte::ansi::Rgb;
use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{App, Hsla, Rgba};

use super::{Palette, contrast};
use crate::preferences::Preferences;

/// Makes the colors of the terminal from the theme of the app.
pub(crate) fn of_the_theme(cx: &App) -> Palette {
    let theme: &Theme = cx.theme();
    let ground = plain(theme.background);
    let ink = plain(theme.foreground);
    let muted = plain(theme.muted_foreground);
    // The names say black and white, and the theme decides what they look like.
    let (black, white) = if theme.is_dark() {
        (contrast::mix(ground, ink, 3), ink)
    } else {
        (ink, contrast::mix(ground, ink, 3))
    };
    // Bold text gets these. They stand out more than the others, and the light ones of the theme
    // do so only on a dark ground.
    let light = |color| contrast::mix(plain(color), ink, 5);
    let named = [
        black,
        plain(theme.red),
        plain(theme.green),
        plain(theme.yellow),
        plain(theme.blue),
        plain(theme.magenta),
        plain(theme.cyan),
        contrast::mix(white, ground, 3),
        muted,
        light(theme.red),
        light(theme.green),
        light(theme.yellow),
        light(theme.blue),
        light(theme.magenta),
        light(theme.cyan),
        white,
    ];
    let least_contrast = Preferences::of(cx).least_contrast();
    Palette {
        ink,
        ground,
        cursor: plain(theme.caret),
        named,
        selected: over(theme.selection, ground),
        found: contrast::mix(ground, plain(theme.yellow), 5),
        least_contrast,
    }
}

/// Returns a color of a frame for drawing.
pub(crate) fn shown(color: Rgb) -> Hsla {
    let part = |value: u8| f32::from(value) / 255.;
    Rgba {
        r: part(color.r),
        g: part(color.g),
        b: part(color.b),
        a: 1.,
    }
    .into()
}

fn plain(color: Hsla) -> Rgb {
    let color = Rgba::from(color);
    Rgb {
        r: byte(color.r),
        g: byte(color.g),
        b: byte(color.b),
    }
}

/// Returns what a color that lets light through looks like on this ground.
fn over(color: Hsla, ground: Rgb) -> Rgb {
    let steps = u16::from(byte(color.a)) >> 4;
    contrast::mix(ground, plain(color), if steps == 15 { 16 } else { steps })
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is limited to a byte, and the standard library has no other way"
)]
fn byte(part: f32) -> u8 {
    (part.clamp(0., 1.) * 255.).round() as u8
}
