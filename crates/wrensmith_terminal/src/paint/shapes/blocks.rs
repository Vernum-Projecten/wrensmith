// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::{Bounds, Hsla, Pixels, Window, fill, point};

/// Draws a block in its cell.
///
/// <https://www.unicode.org/charts/PDF/U2580.pdf>
pub(super) fn paint(sign: char, cell: Bounds<Pixels>, ink: Hsla, window: &mut Window) {
    for (part, light) in parts(sign) {
        let [left, top, right, bottom] = part.map(eighth);
        let bounds = Bounds::from_corners(
            cell.origin + point(cell.size.width * left, cell.size.height * top),
            cell.origin + point(cell.size.width * right, cell.size.height * bottom),
        );
        window.paint_quad(fill(bounds, ink.opacity(light)));
    }
}

fn eighth(count: u8) -> f32 {
    f32::from(count) / 8.
}

/// Returns the parts of a block, as eighths of the cell from the left, the top, the left and the
/// top again, and how much of the ink each has.
fn parts(sign: char) -> Vec<([u8; 4], f32)> {
    const FULL: f32 = 1.;
    let number = u32::from(sign).saturating_sub(0x2580);
    let number = u8::try_from(number).unwrap_or_default();
    match number {
        0x00 => vec![([0, 0, 8, 4], FULL)],
        // From one eighth at the bottom to all of them.
        0x01..=0x08 => vec![([0, 8_u8.saturating_sub(number), 8, 8], FULL)],
        // From seven eighths at the left to one.
        0x09..=0x0f => vec![([0, 0, 0x10_u8.saturating_sub(number), 8], FULL)],
        0x10 => vec![([4, 0, 8, 8], FULL)],
        0x11 => vec![([0, 0, 8, 8], 0.25)],
        0x12 => vec![([0, 0, 8, 8], 0.5)],
        0x13 => vec![([0, 0, 8, 8], 0.75)],
        0x14 => vec![([0, 0, 8, 1], FULL)],
        0x15 => vec![([7, 0, 8, 8], FULL)],
        _ => quarters(number)
            .into_iter()
            .map(|part| (part, FULL))
            .collect(),
    }
}

/// Returns the quarters of a cell that a sign fills.
fn quarters(number: u8) -> Vec<[u8; 4]> {
    const UPPER_LEFT: [u8; 4] = [0, 0, 4, 4];
    const UPPER_RIGHT: [u8; 4] = [4, 0, 8, 4];
    const LOWER_LEFT: [u8; 4] = [0, 4, 4, 8];
    const LOWER_RIGHT: [u8; 4] = [4, 4, 8, 8];
    match number {
        0x16 => vec![LOWER_LEFT],
        0x17 => vec![LOWER_RIGHT],
        0x18 => vec![UPPER_LEFT],
        0x19 => vec![UPPER_LEFT, LOWER_LEFT, LOWER_RIGHT],
        0x1a => vec![UPPER_LEFT, LOWER_RIGHT],
        0x1b => vec![UPPER_LEFT, UPPER_RIGHT, LOWER_LEFT],
        0x1c => vec![UPPER_LEFT, UPPER_RIGHT, LOWER_RIGHT],
        0x1d => vec![UPPER_RIGHT],
        0x1e => vec![UPPER_RIGHT, LOWER_LEFT],
        0x1f => vec![UPPER_RIGHT, LOWER_LEFT, LOWER_RIGHT],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_fills_something_and_stays_in_its_cell() {
        for sign in '\u{2580}'..='\u{259f}' {
            let parts = parts(sign);
            assert!(!parts.is_empty(), "{sign}");
            for ([left, top, right, bottom], _) in parts {
                assert!(
                    left < right && right <= 8 && top < bottom && bottom <= 8,
                    "{sign}"
                );
            }
        }
    }

    #[test]
    fn a_bar_grows_by_one_eighth() {
        assert_eq!(parts('▁'), [([0, 7, 8, 8], 1.)]);
        assert_eq!(parts('▄'), [([0, 4, 8, 8], 1.)]);
        assert_eq!(parts('█'), [([0, 0, 8, 8], 1.)]);
        assert_eq!(parts('▌'), [([0, 0, 4, 8], 1.)]);
        assert_eq!(parts('▏'), [([0, 0, 1, 8], 1.)]);
    }
}
