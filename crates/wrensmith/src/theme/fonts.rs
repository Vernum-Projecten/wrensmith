// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fonts that come with the app, so that it looks the same on every system.
//!
//! They hold Latin, Greek and Cyrillic. For Chinese, Japanese, Korean, Arabic, Hebrew, emoji
//! and other letters, each system adds its own fonts by itself.

use std::borrow::Cow;

use gpui_kit::App;

/// The font of the interface. It is `Inter` renamed, see `build/fonts.rs`.
pub(crate) const INTERFACE: &str = "Wrensmith Sans";
/// The font of code, numbers in fields, and the terminal. It is `JetBrains Mono` renamed.
pub(crate) const CODE: &str = "Wrensmith Mono";

/// One file for each weight, because GPUI on Linux draws a variable font in one weight only.
const FILES: [&[u8]; 8] = [
    include_bytes!(concat!(env!("OUT_DIR"), "/Inter-Regular.ttf")),
    include_bytes!(concat!(env!("OUT_DIR"), "/Inter-Medium.ttf")),
    include_bytes!(concat!(env!("OUT_DIR"), "/Inter-SemiBold.ttf")),
    include_bytes!(concat!(env!("OUT_DIR"), "/Inter-Italic.ttf")),
    include_bytes!(concat!(env!("OUT_DIR"), "/JetBrainsMono-Regular.ttf")),
    include_bytes!(concat!(env!("OUT_DIR"), "/JetBrainsMono-Bold.ttf")),
    include_bytes!(concat!(env!("OUT_DIR"), "/JetBrainsMono-Italic.ttf")),
    include_bytes!(concat!(env!("OUT_DIR"), "/JetBrainsMono-BoldItalic.ttf")),
];

/// Gives the fonts to GPUI. Call it before the first window opens.
///
/// Returns whether the system took them. Without them GPUI draws with a font of the system.
pub(crate) fn add(cx: &App) -> bool {
    let files = FILES.map(Cow::Borrowed).to_vec();
    cx.text_system().add_fonts(files).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{CODE, FILES, INTERFACE};

    fn number(data: &[u8], place: usize) -> usize {
        usize::from(data[place]) << 8 | usize::from(data[place + 1])
    }

    fn long(data: &[u8], place: usize) -> usize {
        number(data, place) << 16 | number(data, place + 2)
    }

    fn table<'a>(font: &'a [u8], tag: &[u8]) -> &'a [u8] {
        let mut tables = (0..number(font, 4)).map(|index| 12 + index * 16);
        let entry = tables
            .find(|entry| font[*entry..].starts_with(tag))
            .unwrap();
        &font[long(font, entry + 8)..][..long(font, entry + 12)]
    }

    /// Returns the texts of a font by their numbers, as Windows and Linux read them.
    fn names(font: &[u8]) -> Vec<(usize, String)> {
        let table = table(font, b"name");
        let records = (0..number(table, 2)).map(|index| 6 + index * 12);
        let wide = records.filter(|record| number(table, *record) == 3);
        wide.map(|record| {
            let start = number(table, 4) + number(table, record + 10);
            let text = &table[start..][..number(table, record + 8)];
            let text: Vec<_> = text
                .as_chunks()
                .0
                .iter()
                .map(|letter| u16::from_be_bytes(*letter))
                .collect();
            (
                number(table, record + 6),
                String::from_utf16(&text).unwrap(),
            )
        })
        .collect()
    }

    /// An installed font with the same name would win from ours on Linux.
    #[test]
    fn the_fonts_have_a_name_that_no_other_font_has() {
        for (index, file) in FILES.into_iter().enumerate() {
            let ours = if index < 4 { INTERFACE } else { CODE };
            let names = names(file);
            let text = |number| names.iter().find(|(name, _)| *name == number);
            // The family that groups the weights, or else the only family.
            let (_, family) = text(16).or_else(|| text(1)).unwrap();
            assert_eq!(family, ours);
            for (number, name) in &names {
                let finds_the_font = [1, 3, 4, 6, 16, 21].contains(number);
                let old = name.contains("Inter") || name.contains("JetBrains");
                assert!(!(finds_the_font && old), "{number}: {name}");
            }
            // Windows can group the weights by this name.
            assert!(text(21).is_none_or(|(_, family)| family == ours));
            let (_, postscript) = text(6).unwrap();
            assert!(!postscript.contains(' '), "{postscript}");
            // The licence asks that the copyright stays.
            let (_, copyright) = text(0).unwrap();
            assert!(copyright.contains("Project Authors"), "{copyright}");
        }
    }

    /// Otherwise Windows and Linux draw our normal text a pixel too tall.
    #[test]
    fn no_letter_is_moved_to_whole_pixels() {
        for file in FILES {
            // The whole program: push 1 and 1, and switch the instructions of every letter off.
            assert_eq!(table(file, b"prep"), [0xB1, 1, 1, 0x8E]);
            // Smooth in both directions at every size, and the two marks for whole pixels are not there.
            assert_eq!(table(file, b"gasp"), [0, 1, 0, 1, 0xFF, 0xFF, 0, 0x0A]);
        }
    }

    #[test]
    fn a_font_file_is_whole() {
        for file in FILES {
            let longs = file.as_chunks::<4>().0.iter();
            let sum = longs.fold(0_u32, |sum, long| {
                sum.wrapping_add(u32::from_be_bytes(*long))
            });
            // <https://learn.microsoft.com/typography/opentype/spec/otff#calculating-checksums>
            assert_eq!(sum, 0xB1B0_AFBA);
        }
    }
}
