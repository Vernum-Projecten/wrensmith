// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, fill, point};

/// The lines of each sign from U+2500 on: how thick it is to the left, up, to the right and down.
/// 1 is thin, 2 is thick, 3 is a double line and 0 is none.
///
/// The names of Unicode say it, such as "down light and right up heavy".
/// <https://www.unicode.org/charts/PDF/U2500.pdf>
const ARMS: [&str; 8] = [
    "1010 2020 0101 0202 0000 0000 0000 0000 0000 0000 0000 0000 0011 0021 0012 0022",
    "1001 2001 1002 2002 0110 0120 0210 0220 1100 2100 1200 2200 0111 0121 0211 0112",
    "0212 0221 0122 0222 1101 2101 1201 1102 1202 2201 2102 2202 1011 2011 1021 2021",
    "1012 2012 1022 2022 1110 2110 1120 2120 1210 2210 1220 2220 1111 2111 1121 2121",
    "1211 1112 1212 2211 1221 2112 1122 2221 2122 2212 1222 2222 0000 0000 0000 0000",
    "3030 0303 0031 0013 0033 3001 1003 3003 0130 0310 0330 3100 1300 3300 0131 0313",
    "0333 3101 1303 3303 3031 1013 3033 3130 1310 3330 3131 1313 3333 0000 0000 0000",
    "0000 0000 0000 0000 1000 0100 0010 0001 2000 0200 0020 0002 1020 0102 2010 0201",
];

/// Is how thick each line of a sign is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Arms {
    left: u8,
    up: u8,
    right: u8,
    down: u8,
}

fn arms(sign: char) -> Option<Arms> {
    let number = usize::try_from(u32::from(sign)).ok()?.checked_sub(0x2500)?;
    let row = ARMS.get(number >> 4)?;
    let mut digits = row
        .split(' ')
        .nth(number & 0xf)?
        .bytes()
        .map(|digit| digit.saturating_sub(b'0'));
    let arms = Arms {
        left: digits.next()?,
        up: digits.next()?,
        right: digits.next()?,
        down: digits.next()?,
    };
    (arms.left | arms.up | arms.right | arms.down != 0).then_some(arms)
}

/// Holds the middle of a cell and the thickness of a thin line, on whole pixels of the screen, so
/// that the lines of two cells meet.
struct Pen {
    cell: Bounds<Pixels>,
    middle: Point<Pixels>,
    thin: Pixels,
}

impl Pen {
    fn new(cell: Bounds<Pixels>, scale: f32) -> Self {
        let whole = |length: Pixels| Pixels::from((f32::from(length) * scale).round() / scale);
        let pixel = Pixels::from(1. / scale);
        let thin = whole(cell.size.width / 8.).max(pixel);
        let middle = |start: Pixels, length: Pixels| {
            // The line has its thickness on both sides of this place, so its edges are whole.
            whole(start + (length - thin) / 2.) + thin / 2.
        };
        Self {
            cell,
            middle: point(
                middle(cell.origin.x, cell.size.width),
                middle(cell.origin.y, cell.size.height),
            ),
            thin,
        }
    }

    /// Returns half of what a line takes. A double line takes three thin ones.
    fn half(&self, weight: u8) -> Pixels {
        self.thin * f32::from(weight) / 2.
    }

    /// Returns a line across from one place to another, as thick as this on both sides.
    fn across(&self, from: Pixels, to: Pixels, half: Pixels) -> Bounds<Pixels> {
        Bounds::from_corners(
            point(from, self.middle.y - half),
            point(to, self.middle.y + half),
        )
    }

    fn down(&self, from: Pixels, to: Pixels, half: Pixels) -> Bounds<Pixels> {
        Bounds::from_corners(
            point(self.middle.x - half, from),
            point(self.middle.x + half, to),
        )
    }

    fn end(&self) -> Point<Pixels> {
        self.cell.origin + point(self.cell.size.width, self.cell.size.height)
    }

    /// Returns the lines of these arms, each as far as `reach` over the middle.
    fn lines(&self, arms: Arms, half: impl Fn(u8) -> Pixels) -> Vec<Bounds<Pixels>> {
        // Where two lines meet, each one goes on to the far edge of the other one.
        let tall = half(arms.up.max(arms.down));
        let wide = half(arms.left.max(arms.right));
        let mut lines = Vec::new();
        if arms.left > 0 {
            let to = self.middle.x + tall;
            lines.push(self.across(self.cell.origin.x, to, half(arms.left)));
        }
        if arms.right > 0 {
            let from = self.middle.x - tall;
            lines.push(self.across(from, self.end().x, half(arms.right)));
        }
        if arms.up > 0 {
            let to = self.middle.y + wide;
            lines.push(self.down(self.cell.origin.y, to, half(arms.up)));
        }
        if arms.down > 0 {
            let from = self.middle.y - wide;
            lines.push(self.down(from, self.end().y, half(arms.down)));
        }
        lines
    }
}

pub(super) fn paint(
    sign: char,
    cell: Bounds<Pixels>,
    ink: Hsla,
    ground: Hsla,
    scale: f32,
    window: &mut Window,
) {
    let pen = Pen::new(cell, scale);
    if let Some(arms) = arms(sign) {
        paint_arms(&pen, arms, ink, ground, window);
        return;
    }
    let (first, last) = (cell.origin, pen.end());
    let upper_right = point(last.x, first.y);
    let lower_left = point(first.x, last.y);
    match sign {
        '\u{256d}' => paint_arc(&pen, last.x, last.y, ink, window),
        '\u{256e}' => paint_arc(&pen, first.x, last.y, ink, window),
        '\u{256f}' => paint_arc(&pen, first.x, first.y, ink, window),
        '\u{2570}' => paint_arc(&pen, last.x, first.y, ink, window),
        '\u{2571}' => paint_line(&pen, lower_left, upper_right, ink, window),
        '\u{2572}' => paint_line(&pen, first, last, ink, window),
        '\u{2573}' => {
            paint_line(&pen, lower_left, upper_right, ink, window);
            paint_line(&pen, first, last, ink, window);
        }
        _ => paint_dashes(&pen, sign, ink, window),
    }
}

fn paint_arms(pen: &Pen, arms: Arms, ink: Hsla, ground: Hsla, window: &mut Window) {
    for line in pen.lines(arms, |weight| pen.half(weight)) {
        window.paint_quad(fill(line, ink));
    }
    let only = |arms: Arms, wanted: fn(u8) -> bool| {
        let keep = |weight| if wanted(weight) { weight } else { 0 };
        Arms {
            left: keep(arms.left),
            up: keep(arms.up),
            right: keep(arms.right),
            down: keep(arms.down),
        }
    };
    let double = only(arms, |weight| weight == 3);
    if double.left | double.up | double.right | double.down == 0 {
        return;
    }
    // A double line is a wide one with its middle taken out.
    let thin = pen.half(1);
    for line in pen.lines(
        double,
        |weight| if weight == 0 { Pixels::ZERO } else { thin },
    ) {
        window.paint_quad(fill(line, ground));
    }
    // A single line that crosses it goes on in the middle.
    let single = only(arms, |weight| weight == 1);
    if single.up > 0 && single.down > 0 {
        let line = pen.down(pen.cell.origin.y, pen.end().y, thin);
        window.paint_quad(fill(line, ink));
    }
    if single.left > 0 && single.right > 0 {
        let line = pen.across(pen.cell.origin.x, pen.end().x, thin);
        window.paint_quad(fill(line, ink));
    }
}

/// Draws a round corner from the middle of one edge to the middle of another one.
fn paint_arc(pen: &Pen, x: Pixels, y: Pixels, ink: Hsla, window: &mut Window) {
    let middle = pen.middle;
    let radius = (x - middle.x).abs().min((y - middle.y).abs());
    let toward = |from: Pixels, to: Pixels| from + if to > from { radius } else { -radius };
    let mut path = PathBuilder::stroke(pen.thin);
    path.move_to(point(middle.x, y));
    path.line_to(point(middle.x, toward(middle.y, y)));
    path.curve_to(point(toward(middle.x, x), middle.y), middle);
    path.line_to(point(x, middle.y));
    paint_path(path, ink, window);
}

fn paint_line(pen: &Pen, from: Point<Pixels>, to: Point<Pixels>, ink: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(pen.thin);
    path.move_to(from);
    path.line_to(to);
    paint_path(path, ink, window);
}

fn paint_path(path: PathBuilder, ink: Hsla, window: &mut Window) {
    match path.build() {
        Ok(path) => window.paint_path(path, ink),
        Err(error) => tracing::warn!(%error, "a sign cannot be drawn"),
    }
}

/// Returns how many dashes a sign has, whether they stand upright and whether they are thick.
fn dashes(sign: char) -> Option<(u8, bool, bool)> {
    let number = u32::from(sign);
    let count = match number {
        0x2504..=0x2507 => 3,
        0x2508..=0x250b => 4,
        0x254c..=0x254f => 2,
        _ => return None,
    };
    Some((count, number & 2 != 0, number & 1 != 0))
}

fn paint_dashes(pen: &Pen, sign: char, ink: Hsla, window: &mut Window) {
    let Some((count, is_upright, is_thick)) = dashes(sign) else {
        return;
    };
    let half = pen.half(if is_thick { 2 } else { 1 });
    let (start, length) = if is_upright {
        (pen.cell.origin.y, pen.cell.size.height)
    } else {
        (pen.cell.origin.x, pen.cell.size.width)
    };
    let step = length / f32::from(count);
    for number in 0..count {
        // Half of the gap is on each side, so that it is the same between two cells.
        let from = start + step * (f32::from(number) + 0.2);
        let to = from + step * 0.6;
        let dash = if is_upright {
            pen.down(from, to, half)
        } else {
            pen.across(from, to, half)
        };
        window.paint_quad(fill(dash, ink));
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::size;

    use super::*;

    #[test]
    fn every_sign_has_a_way_to_be_drawn() {
        for sign in '\u{2500}'..='\u{257f}' {
            let is_curved = matches!(sign, '\u{256d}'..='\u{2573}');
            let ways = [arms(sign).is_some(), dashes(sign).is_some(), is_curved];
            assert_eq!(ways.into_iter().filter(|way| *way).count(), 1, "{sign}");
        }
    }

    #[test]
    fn the_arms_are_those_of_the_names() {
        let arms = |sign| arms(sign).map(|arms| [arms.left, arms.up, arms.right, arms.down]);
        assert_eq!(arms('─'), Some([1, 0, 1, 0]));
        assert_eq!(arms('┌'), Some([0, 0, 1, 1]));
        assert_eq!(arms('╋'), Some([2, 2, 2, 2]));
        assert_eq!(arms('╞'), Some([0, 1, 3, 1]));
        assert_eq!(arms('╿'), Some([0, 2, 0, 1]));
        assert_eq!(dashes('┋'), Some((4, true, true)));
        assert_eq!(dashes('╌'), Some((2, false, false)));
    }

    /// A line ends where the next cell begins, at every scale of a screen.
    #[test]
    fn the_lines_of_two_cells_meet() {
        for scale in [1., 1.25, 1.5, 2.] {
            let one = |length: f32| Pixels::from(length);
            let cell = Bounds::new(point(one(7.8), one(17.5)), size(one(7.8), one(17.5)));
            let pen = Pen::new(cell, scale);
            let cross = arms('┼').unwrap();
            let lines = pen.lines(cross, |weight| pen.half(weight));
            assert!(lines.iter().any(|line| line.origin.x == cell.origin.x));
            assert!(lines.iter().any(|line| line.origin.y == cell.origin.y));
            let edge = f32::from(pen.middle.x - pen.thin / 2.) * scale;
            assert!((edge - edge.round()).abs() < 0.01, "{edge} at {scale}");
            assert!(f32::from(pen.thin) * scale >= 0.99);
        }
    }
}
