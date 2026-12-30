// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::vte::ansi::Rgb;

/// In how many steps a color goes to black or white. It is a power of two.
const STEPS: u16 = 16;

/// Returns how well two colors can be told apart, from 1 to 21.
///
/// <https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio>
pub(crate) fn between(one: Rgb, other: Rgb) -> f32 {
    let (one, other) = (light(one), light(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// <https://www.w3.org/TR/WCAG22/#dfn-relative-luminance>
fn light(color: Rgb) -> f32 {
    let part = |value: u8| {
        let value = f32::from(value) / 255.;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(color.r) + 0.7152 * part(color.g) + 0.0722 * part(color.b)
}

/// Moves a color to black or white until it can be read on this ground, and no further.
pub(crate) fn readable(ink: Rgb, ground: Rgb, least: f32) -> Rgb {
    if between(ink, ground) >= least {
        return ink;
    }
    let black = Rgb { r: 0, g: 0, b: 0 };
    let white = Rgb {
        r: 255,
        g: 255,
        b: 255,
    };
    let end = if between(black, ground) >= between(white, ground) {
        black
    } else {
        white
    };
    (1..STEPS)
        .map(|step| mix(ink, end, step))
        .find(|color| between(*color, ground) >= least)
        .unwrap_or(end)
}

/// Mixes two colors. With 0 steps it is the first one, and with 16 the other one.
pub(crate) fn mix(from: Rgb, to: Rgb, step: u16) -> Rgb {
    let step = step.min(STEPS);
    let part = |from: u8, to: u8| {
        let sum = u16::from(from) * (STEPS - step) + u16::from(to) * step;
        u8::try_from(sum >> STEPS.trailing_zeros()).unwrap_or(u8::MAX)
    };
    Rgb {
        r: part(from.r, to.r),
        g: part(from.g, to.g),
        b: part(from.b, to.b),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn color() -> impl Strategy<Value = Rgb> {
        any::<(u8, u8, u8)>().prop_map(|(r, g, b)| Rgb { r, g, b })
    }

    proptest! {
        #[test]
        fn every_text_can_be_read_on_every_ground(ink in color(), ground in color()) {
            prop_assert!(between(readable(ink, ground, 4.5), ground) >= 4.5);
            // No text reaches 7 on a middle grey. Then it is black or white.
            let strong = readable(ink, ground, 7.);
            let ends = strong == Rgb { r: 0, g: 0, b: 0 }
                || strong == Rgb { r: 255, g: 255, b: 255 };
            prop_assert!(between(strong, ground) >= 7. || ends);
        }
    }

    #[test]
    fn a_color_that_can_be_read_stays() {
        let ink = Rgb {
            r: 200,
            g: 200,
            b: 0,
        };
        let ground = Rgb { r: 0, g: 0, b: 0 };
        assert_eq!(readable(ink, ground, 4.5), ink);
        assert!(
            (between(
                ground,
                Rgb {
                    r: 255,
                    g: 255,
                    b: 255
                }
            ) - 21.)
                .abs()
                < 0.01
        );
    }
}
