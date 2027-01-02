// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! How far a number goes while a person drags it, without a window.

use wrensmith_link::message::{SceneText, ValueLimits};

use super::content::OneNumber;
use super::texts::{Number, number_for_file, number_for_person, of_one, plain, read_number};

/// A number that a person drags, in the unit that they read.
pub(super) struct Dragged {
    from: From,
    /// How far it is from where it began, with all digits.
    way: f64,
    /// How far one point of the screen goes.
    step: f64,
    of_one: f64,
    /// Nothing for the degrees of a rotation, which have no limits.
    inside: Option<(Number, ValueLimits)>,
}

enum From {
    /// A large id has more digits than a fraction holds.
    Whole(i128),
    Fraction(f64),
}

impl Dragged {
    /// Returns nothing when the text in the field is no number.
    pub(super) fn new(text: &str, unit: Option<&str>, one: Option<&OneNumber>) -> Option<Self> {
        let text = plain(text, unit)?;
        let value = read_number(&text)?;
        let of_one = of_one(unit);
        let is_whole = one.is_some_and(|one| one.number == Number::Whole);
        // A large number goes faster, such as the brightness of the sun.
        let size = value.abs().max(1.);
        let step = match unit {
            _ if is_whole => 0.1 * (size / 10.).max(1.),
            Some("deg" | "%") => 1.,
            _ => 0.01 * size,
        };
        let limit = |text: &Option<SceneText>| read_number(text.as_ref()?.as_str());
        let limits = one.map(|one| &one.limits);
        let range = limits.and_then(|all| Some((limit(&all.most)? - limit(&all.least)?) * of_one));
        // The whole range takes at least 200 points of the screen.
        let step = range.map_or(step, |range| step.min(range / 200.));
        Some(Self {
            from: if is_whole {
                From::Whole(text.parse().ok()?)
            } else {
                From::Fraction(value)
            },
            way: 0.,
            step,
            of_one,
            inside: one.map(|one| (one.number, one.limits.clone())),
        })
    }

    /// Goes on by this many points of the screen, and returns the number for the field. It stays within its limits,
    /// and comes back from there at once.
    pub(super) fn go(&mut self, points: f64) -> String {
        self.way += points * self.step;
        let wanted = match &self.from {
            From::Whole(from) => {
                let way: i128 = format!("{:.0}", self.way).parse().unwrap_or_default();
                from.saturating_add(way).to_string()
            }
            From::Fraction(from) => {
                // No more digits than one point of the screen changes.
                let digits = (1..=9).find(|digits| self.step >= 0.1_f64.powi(*digits));
                let digits = digits.map_or(9, |digits| usize::try_from(digits).unwrap_or(9));
                let text = format!("{:.digits$}", from + self.way);
                let value = read_number(&text).unwrap_or(*from);
                (value + 0.).to_string()
            }
        };
        let Some((number, limits)) = &self.inside else {
            return wanted;
        };
        let Ok(inside) = number_for_file(&wanted, *number, self.of_one, limits) else {
            return wanted;
        };
        let shown = number_for_person(&inside, *number, self.of_one);
        if let (Some(shown), Some(wanted)) = (read_number(&shown), read_number(&wanted))
            && (shown - wanted).abs() > self.step
        {
            self.way += shown - wanted;
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::ValueLimits;

    use super::{Dragged, Number, OneNumber};

    fn limits(least: &str, most: &str) -> ValueLimits {
        ValueLimits {
            least: Some(least.into()),
            most: Some(most.into()),
            below: None,
        }
    }

    #[test]
    fn a_dragged_number_goes_as_fast_as_it_is_large() {
        let one = |number, text: &str, limits| OneNumber {
            number,
            text: text.into(),
            limits,
        };
        let free = ValueLimits::default;
        let drag = |text: &str, unit, one: Option<OneNumber>, points: &[f64]| {
            let mut number = Dragged::new(text, unit, one.as_ref()).unwrap();
            points
                .iter()
                .map(|points| number.go(*points))
                .collect::<Vec<_>>()
        };
        let single = one(Number::Single, "2.5", free());
        assert_eq!(
            drag("2.5", Some("m"), Some(single), &[10., -20.]),
            ["2.75", "2.25"]
        );
        let sun = one(Number::Single, "10000.0", free());
        assert_eq!(drag("10000", None, Some(sun), &[3.]), ["10300"]);
        assert_eq!(drag("90", Some("deg"), None, &[45., -180.]), ["135", "-45"]);
        let id = one(
            Number::Whole,
            "9007199254740993",
            limits("0", "18446744073709551615"),
        );
        let moved = drag("9007199254740993", None, Some(id), &[0., -1e9]);
        assert_eq!(moved, ["9007199254740993", "0"]);
        // It stays at its end, and leaves it with the first point back.
        let share = one(Number::Single, "0.5", limits("0.0", "1.0"));
        assert_eq!(
            drag("50", Some("%"), Some(share), &[500., -2.]),
            ["100", "99"]
        );
        assert!(Dragged::new("a lot", None, None).is_none());
    }
}
