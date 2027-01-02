// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A colour that can be brighter than white, as things that glow have it.

use gpui_kit::component::Colorize;
use gpui_kit::{Hsla, Rgba};

/// More than any glow needs, and a number that Bevy can still count with.
pub(super) const MOST: f32 = 1_000_000.;

/// So near to each other, nobody sees a difference.
const NEAR: f32 = 0.001;

/// A colour of the screen, and how many times its light is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Light {
    pub(super) colour: Hsla,
    /// One for a colour without glow, and never less.
    pub(super) times: f32,
}

impl Light {
    /// Finds the colour and the glow for red, green and blue as amounts of light. White has one of each.
    pub(super) fn of_amounts(amounts: [f32; 3], opacity: f32) -> Option<Self> {
        if !amounts.iter().all(|it| (0. ..=MOST).contains(it)) {
            return None;
        }
        let times = amounts.into_iter().fold(1., f32::max);
        let [r, g, b] = amounts.map(|amount| for_screen(amount / times));
        let colour = Rgba {
            r,
            g,
            b,
            a: opacity,
        };
        Some(Self {
            colour: colour.into(),
            times,
        })
    }

    /// Returns red, green and blue as amounts of light.
    pub(super) fn amounts(self) -> [f32; 3] {
        let Rgba { r, g, b, .. } = self.colour.into();
        [r, g, b].map(|part| as_light(part) * self.times)
    }

    pub(super) fn has_glow(self) -> bool {
        self.times > 1.
    }

    /// Whether both look the same. The file has no glow for itself, so a dark colour with much of it comes back as a
    /// light one with less.
    pub(super) fn looks_like(self, other: Self) -> bool {
        if !self.has_glow() && !other.has_glow() {
            return self.colour == other.colour;
        }
        let parts = self.amounts().into_iter().zip(other.amounts());
        let mut parts = parts.chain([(self.colour.a, other.colour.a)]);
        parts.all(|(one, two)| (one - two).abs() <= NEAR * one.max(two).max(1.))
    }

    /// Whether both have the same code and glow for a person.
    pub(super) fn reads_like(self, other: Self) -> bool {
        self.code() == other.code()
    }

    /// Returns the code of the colour, and how many times its light is there.
    pub(super) fn code(self) -> String {
        let code = self.colour.to_hex();
        if self.has_glow() {
            format!("{code} x{}", times_for_person(self.times))
        } else {
            code
        }
    }
}

impl From<Hsla> for Light {
    fn from(colour: Hsla) -> Self {
        Self { colour, times: 1. }
    }
}

/// Returns a number with at most two digits behind the point.
pub(super) fn times_for_person(times: f32) -> String {
    let text = format!("{times:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Reads a number that a person typed.
pub(super) fn read(text: &str) -> Option<f32> {
    let number = text.trim().parse().ok();
    number.filter(|number: &f32| number.is_finite())
}

/// NOTE: IEC 61966-2-1, which Bevy uses too: how much light a part of a colour on the screen is.
fn as_light(part: f32) -> f32 {
    if part <= 0.040_45 {
        part / 12.92
    } else {
        ((part + 0.055) / 1.055).powf(2.4)
    }
}

fn for_screen(amount: f32) -> f32 {
    if amount <= 0.003_130_8 {
        amount * 12.92
    } else {
        1.055 * amount.powf(1. / 2.4) - 0.055
    }
}

/// Returns the amounts of light for red, green and blue as the screen has them, also above white.
pub(super) fn light_of(parts: [f32; 3]) -> [f32; 3] {
    parts.map(as_light)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Hsla, rgb};

    use super::{Light, MOST};

    #[expect(clippy::disallowed_methods, reason = "no screen shows it")]
    fn light(colour: u32, times: f32) -> Light {
        Light {
            colour: Hsla::from(rgb(colour)),
            times,
        }
    }

    #[test]
    fn a_glow_comes_back_from_its_amounts() {
        for (colour, times) in [
            (0x00_FF_00_00, 4.),
            (0x00_D8_59_3B, 4.),
            (0x00_80_80_80, 1.5),
            (0x00_FF_FF_FF, 1000.),
            (0x00_12_34_56, 1.),
        ] {
            let chosen = light(colour, times);
            let back = Light::of_amounts(chosen.amounts(), 1.).unwrap();
            assert!(chosen.looks_like(back), "{chosen:?} {back:?}");
        }
        let bright = Light::of_amounts([4., 0., 0.], 1.).unwrap();
        assert_eq!(bright.code(), "#FF0000 x4");
        assert_eq!(light(0x00_FF_00_00, 2.25).code(), "#FF0000 x2.25");
        assert_eq!(light(0x00_FF_00_00, 1.).code(), "#FF0000");
    }

    #[test]
    fn another_glow_looks_different() {
        let red = light(0x00_FF_00_00, 4.);
        assert!(!red.looks_like(light(0x00_FF_00_00, 4.1)));
        assert!(!red.looks_like(light(0x00_FF_00_00, 1.)));
        assert!(!light(0x00_FF_00_00, 1.).looks_like(light(0x00_FE_00_00, 1.)));
    }

    #[test]
    fn what_no_light_can_be_has_no_colour() {
        for wrong in [-0.1, f32::NAN, f32::INFINITY, MOST * 2.] {
            assert_eq!(Light::of_amounts([wrong, 0., 0.], 1.), None, "{wrong}");
        }
    }
}
