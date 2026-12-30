// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

use super::contrast;

/// Holds the colors that a program can name, and how well text has to stand out.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Palette {
    pub(crate) ink: Rgb,
    pub(crate) ground: Rgb,
    pub(crate) cursor: Rgb,
    /// The eight colors and their light ones, in the order of the numbers.
    pub(crate) named: [Rgb; 16],
    /// What lies behind selected text.
    pub(crate) selected: Rgb,
    /// What lies behind text that was found.
    pub(crate) found: Rgb,
    pub(crate) least_contrast: f32,
}

impl Palette {
    /// Returns the color with this number, as a program may have changed it.
    pub(crate) fn numbered(&self, number: usize, changed: &Colors) -> Rgb {
        if number < COLORS
            && let Some(color) = changed[number]
        {
            return color;
        }
        let half = |color| contrast::mix(color, self.ground, 8);
        match number {
            0..=15 => self.named.get(number).copied().unwrap_or(self.ink),
            16..=255 => of_the_table(number),
            // The names behind the 256 numbers, in the order of `NamedColor`.
            257 => self.numbered_ground(changed),
            258 => self.cursor,
            259..=266 => half(self.numbered(number.saturating_sub(259), changed)),
            268 => half(self.numbered(256, changed)),
            _ => changed[256].unwrap_or(self.ink),
        }
    }

    fn numbered_ground(&self, changed: &Colors) -> Rgb {
        changed[257].unwrap_or(self.ground)
    }

    /// Returns a color of a cell. Bold text gets the light one of the eight colors, as in `xterm`.
    pub(crate) fn of(&self, color: Color, is_bold: bool, changed: &Colors) -> Rgb {
        match color {
            Color::Spec(color) => color,
            Color::Indexed(number) => self.numbered(number.into(), changed),
            Color::Named(name) => {
                let name = if is_bold { name.to_bright() } else { name };
                self.numbered(number(name), changed)
            }
        }
    }
}

/// How many colors `alacritty_terminal` keeps for a program.
const COLORS: usize = alacritty_terminal::term::color::COUNT;

#[expect(
    clippy::as_conversions,
    reason = "the names are numbers, and have no other way to them"
)]
fn number(name: NamedColor) -> usize {
    name as usize
}

/// Returns a color of the cube or one of the greys, which are the same in every terminal.
///
/// <https://invisible-island.net/xterm/ctlseqs/ctlseqs.html>
fn of_the_table(number: usize) -> Rgb {
    let level = |step: usize| {
        [0, 95, 135, 175, 215, 255]
            .get(step)
            .copied()
            .unwrap_or_default()
    };
    if let Some(grey) = number.checked_sub(232) {
        let grey = u8::try_from(grey.saturating_mul(10).saturating_add(8)).unwrap_or(u8::MAX);
        return Rgb {
            r: grey,
            g: grey,
            b: grey,
        };
    }
    let number = number.saturating_sub(16);
    Rgb {
        r: level(number.div_euclid(36)),
        g: level(number.div_euclid(6).rem_euclid(6)),
        b: level(number.rem_euclid(6)),
    }
}

#[cfg(test)]
pub(crate) fn for_tests() -> Palette {
    let grey = |value| Rgb {
        r: value,
        g: value,
        b: value,
    };
    let mut named = [grey(0); 16];
    for (number, color) in named.iter_mut().enumerate() {
        let on = |bit: usize| if number & bit == 0 { 40 } else { 200 };
        *color = Rgb {
            r: on(1),
            g: on(2),
            b: on(4),
        };
    }
    Palette {
        ink: grey(240),
        ground: grey(20),
        cursor: grey(250),
        named,
        selected: Rgb {
            r: 29,
            g: 57,
            b: 99,
        },
        found: Rgb { r: 90, g: 70, b: 0 },
        least_contrast: 4.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_the_one_of_xterm() {
        let color = |r, g, b| Rgb { r, g, b };
        assert_eq!(of_the_table(16), color(0, 0, 0));
        assert_eq!(of_the_table(208), color(255, 135, 0));
        assert_eq!(of_the_table(231), color(255, 255, 255));
        assert_eq!(of_the_table(232), color(8, 8, 8));
        assert_eq!(of_the_table(255), color(238, 238, 238));
    }

    #[test]
    fn a_program_can_change_a_color_and_the_names_follow() {
        let palette = for_tests();
        let mut changed = Colors::default();
        let red = Color::Named(NamedColor::Red);
        assert_eq!(palette.of(red, false, &changed), palette.named[1]);
        assert_eq!(palette.of(red, true, &changed), palette.named[9]);
        let new = Rgb { r: 1, g: 2, b: 3 };
        changed[1] = Some(new);
        assert_eq!(palette.of(red, false, &changed), new);
        let ground = Color::Named(NamedColor::Background);
        assert_eq!(palette.of(ground, false, &changed), palette.ground);
        assert_eq!(palette.numbered(9999, &changed), palette.ink);
    }
}
