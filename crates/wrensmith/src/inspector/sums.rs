// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Sums that a person types into a field for a number, such as `90/2` or `(1.5 + 2) * 3`.

use std::iter::Peekable;
use std::str::Chars;

/// Nobody types as many brackets inside each other, and each one takes room in the memory of the program.
const DEEPEST: u8 = 20;

/// From here on a fraction does not hold every whole number.
const LARGEST: f64 = 9_007_199_254_740_992.;

/// Works a sum out. Multiplying and dividing come before adding. Returns nothing for anything else, and for a result
/// that is no number, such as `1/0`.
pub(super) fn work_out(typed: &str, unit: Option<&str>) -> Option<f64> {
    let mut sum = Sum {
        rest: typed.chars().peekable(),
        unit,
        depth: 0,
    };
    let result = sum.added().filter(|result| result.abs() < LARGEST)?;
    sum.skip_room();
    let is_whole_text = sum.rest.peek().is_none();
    if !is_whole_text || result.fract() == 0. {
        return is_whole_text.then_some(result);
    }
    // What arithmetic leaves over goes, so that 0.1 + 0.2 is 0.3.
    format!("{result:.11e}").parse().ok()
}

struct Sum<'a> {
    rest: Peekable<Chars<'a>>,
    /// It can stand behind each number.
    unit: Option<&'a str>,
    depth: u8,
}

impl Sum<'_> {
    fn skip_room(&mut self) {
        while self.rest.next_if(|sign| sign.is_whitespace()).is_some() {}
    }

    fn next_of(&mut self, signs: &[char]) -> Option<char> {
        self.skip_room();
        self.rest.next_if(|sign| signs.contains(sign))
    }

    fn added(&mut self) -> Option<f64> {
        let mut all = self.multiplied()?;
        while let Some(sign) = self.next_of(&['+', '-']) {
            let next = self.multiplied()?;
            all += if sign == '-' { -next } else { next };
        }
        Some(all)
    }

    fn multiplied(&mut self) -> Option<f64> {
        let mut all = self.one()?;
        while let Some(sign) = self.next_of(&['*', '/', '×', '÷']) {
            let next = self.one()?;
            all = if matches!(sign, '/' | '÷') {
                all / next
            } else {
                all * next
            };
        }
        Some(all)
    }

    /// Reads a number or what stands in brackets, with a sign before it.
    fn one(&mut self) -> Option<f64> {
        let mut is_below = false;
        while let Some(sign) = self.next_of(&['+', '-']) {
            is_below ^= sign == '-';
        }
        let one = if self.next_of(&['(']).is_some() {
            self.depth = self.depth.checked_add(1).filter(|it| *it <= DEEPEST)?;
            let inside = self.added()?;
            self.next_of(&[')'])?;
            self.skip_unit()?;
            self.depth = self.depth.saturating_sub(1);
            inside
        } else {
            self.number()?
        };
        Some(if is_below { -one } else { one })
    }

    fn number(&mut self) -> Option<f64> {
        let mut digits = String::new();
        let is_part = |sign: &char| sign.is_ascii_digit() || matches!(sign, '.' | ',');
        while let Some(sign) = self.rest.next_if(is_part) {
            digits.push(if sign == ',' { '.' } else { sign });
        }
        self.skip_unit()?;
        digits.parse().ok()
    }

    /// Goes past the unit behind a number or a bracket. Returns nothing for another word that begins like it.
    fn skip_unit(&mut self) -> Option<()> {
        self.skip_room();
        let mut unit = self.unit.unwrap_or_default().chars();
        if let Some(first) = unit.next()
            && self.rest.next_if_eq(&first).is_some()
        {
            for sign in unit {
                self.rest.next_if_eq(&sign)?;
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::work_out;

    #[test]
    fn a_sum_has_its_result() {
        for (typed, result) in [
            ("90/2", 45.),
            ("1.5*3", 4.5),
            ("1,5 + 2,5", 4.),
            ("2 + 3 * 4", 14.),
            ("(2 + 3) * 4", 20.),
            ("10 - 4 - 3", 3.),
            ("-(1 - 3)", 2.),
            ("2 * -3", -6.),
            ("0.1 + 0.2", 0.3),
            ("1234567890123 + 1", 1_234_567_890_124.),
            ("3 × 4 ÷ 2", 6.),
            ("90° / 2", 45.),
            ("360°/8°", 45.),
            ("(90/2)°", 45.),
            ("2 * (90° / 2)° + 1", 91.),
        ] {
            assert_eq!(work_out(typed, Some("°")), Some(result), "{typed}");
        }
        assert_eq!(work_out("2km + 3 km", Some("km")), Some(5.));
    }

    #[test]
    fn nothing_else_is_a_sum() {
        let deep = format!("{}1{}", "(".repeat(40), ")".repeat(40));
        for typed in [
            "",
            "+",
            "1 +",
            "1 2",
            "(1",
            "1)",
            "()",
            "1.5.2",
            "1,000.5 + 1",
            "1/0",
            "0/0",
            "a + 1",
            "2^3",
            "9007199254740993 + 0",
            &deep,
        ] {
            assert_eq!(work_out(typed, Some("°")), None, "{typed}");
        }
    }
}
