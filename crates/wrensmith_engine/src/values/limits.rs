// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The limits that a game writes beside a field, such as `#[reflect(@0.0..=1.0)]`.
//!
//! Nobody checks them there, so they can be endless, turned around or outside of the type. The app gets only what it
//! can use without a look.

use std::any::TypeId;
use std::num::{
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroIsize, NonZeroU8, NonZeroU16, NonZeroU32,
    NonZeroU64, NonZeroUsize,
};
use std::ops::{Range, RangeFrom, RangeInclusive, RangeTo, RangeToInclusive};

use bevy::reflect::attributes::CustomAttributes;
use wrensmith_link::message::{SceneText, ValueLimits};

/// What a type of whole numbers can hold.
#[derive(Clone, Copy, Debug)]
pub(super) struct Whole {
    least: i128,
    /// Nothing for `u128`, which has larger ones than `i128`.
    most: Option<i128>,
}

/// A number from a note.
#[derive(Clone, Copy, Debug)]
enum Number {
    Whole(i128),
    Fraction(f64),
}

/// The three ends that a note can give.
#[derive(Clone, Copy, Debug, Default)]
struct Noted {
    least: Option<Number>,
    most: Option<Number>,
    below: Option<Number>,
}

/// Returns what a type of whole numbers can hold.
pub(super) fn whole(kind: TypeId) -> Option<Whole> {
    macro_rules! of_types {
        ($($number:ty),*) => {
            $(
                if kind == TypeId::of::<$number>() {
                    // Some of these types turn into no other one.
                    let least = <$number>::MIN.to_string().parse().ok()?;
                    let most = <$number>::MAX.to_string().parse().ok();
                    return Some(Whole { least, most });
                }
            )*
        };
    }
    of_types!(
        i8,
        i16,
        i32,
        i64,
        i128,
        isize,
        u8,
        u16,
        u32,
        u64,
        u128,
        usize,
        NonZeroI8,
        NonZeroI16,
        NonZeroI32,
        NonZeroI64,
        NonZeroIsize,
        NonZeroU8,
        NonZeroU16,
        NonZeroU32,
        NonZeroU64,
        NonZeroUsize
    );
    None
}

/// Returns the limits of a type of whole numbers itself.
pub(super) fn of_type(whole: Whole) -> ValueLimits {
    ValueLimits {
        least: Some(text(whole.least)),
        most: Some(whole.most.map_or_else(|| text(u128::MAX), text)),
        below: None,
    }
}

/// Reads the limits at a field. Rust takes `@0.0..=1.0` for a range of `f64`, whatever the field is, so every kind of
/// number counts for every field. What is in a value with others inside it counts as `f64`.
pub(super) fn limits(notes: &CustomAttributes, field: TypeId) -> ValueLimits {
    let Some(found) = noted(notes) else {
        return ValueLimits::default();
    };
    match whole(field) {
        Some(of_type) => found.whole(of_type),
        _ if field == TypeId::of::<f32>() => found.fraction(f64::from(f32::MAX), |number| {
            format!("{:?}", as_f32(number)).into()
        }),
        _ => found.fraction(f64::MAX, |number| format!("{number:?}").into()),
    }
}

fn noted(notes: &CustomAttributes) -> Option<Noted> {
    macro_rules! of_numbers {
        ($($number:ty => $make:expr),* $(,)?) => {
            $(
                if let Some(range) = notes.get::<RangeInclusive<$number>>() {
                    let (least, most) = (Some($make(*range.start())), Some($make(*range.end())));
                    return Some(Noted { least, most, below: None });
                }
                if let Some(range) = notes.get::<Range<$number>>() {
                    let (least, below) = (Some($make(range.start)), Some($make(range.end)));
                    return Some(Noted { least, most: None, below });
                }
                if let Some(range) = notes.get::<RangeFrom<$number>>() {
                    let least = Some($make(range.start));
                    return Some(Noted { least, ..Noted::default() });
                }
                if let Some(range) = notes.get::<RangeToInclusive<$number>>() {
                    let most = Some($make(range.end));
                    return Some(Noted { most, ..Noted::default() });
                }
                if let Some(range) = notes.get::<RangeTo<$number>>() {
                    let below = Some($make(range.end));
                    return Some(Noted { below, ..Noted::default() });
                }
            )*
        };
    }
    let fraction = Number::Fraction;
    of_numbers!(
        f32 => |number| fraction(f64::from(number)),
        f64 => fraction,
        i8 => small, i16 => small, i32 => small, i64 => small, i128 => small, isize => large,
        u8 => small, u16 => small, u32 => small, u64 => small, u128 => large, usize => large,
    );
    None
}

fn small(number: impl Into<i128>) -> Number {
    Number::Whole(number.into())
}

/// Nobody writes a limit that `i128` cannot hold, and it means no limit then.
fn large(number: impl TryInto<i128>) -> Number {
    Number::Whole(number.try_into().unwrap_or(i128::MAX))
}

impl Noted {
    fn whole(self, of_type: Whole) -> ValueLimits {
        let least = self.least.and_then(|least| match least {
            Number::Whole(least) => Some(least),
            Number::Fraction(least) => to_whole(least.ceil()),
        });
        let most = self.most.and_then(|most| match most {
            Number::Whole(most) => Some(most),
            Number::Fraction(most) => to_whole(most.floor()),
        });
        let below = self.below.and_then(|below| match below {
            Number::Whole(below) => Some(below.saturating_sub(1)),
            Number::Fraction(below) => to_whole(below.ceil()).map(|below| below.saturating_sub(1)),
        });
        let most = most.or(below);
        let (from, to) = (
            least.map_or(of_type.least, |least| least.max(of_type.least)),
            most.unwrap_or(i128::MAX)
                .min(of_type.most.unwrap_or(i128::MAX)),
        );
        if from > to {
            return ValueLimits::default();
        }
        ValueLimits {
            least: least.map(|_| text(from)),
            most: most.map(|_| text(to)),
            below: None,
        }
    }

    fn fraction(self, largest: f64, write: impl Fn(f64) -> SceneText) -> ValueLimits {
        let number = |number: Option<Number>| {
            let number = match number? {
                Number::Whole(number) => whole_as_fraction(number),
                Number::Fraction(number) => number,
            };
            number.is_finite().then(|| number.clamp(-largest, largest))
        };
        let (least, most, below) = (number(self.least), number(self.most), number(self.below));
        let fits = |least: f64| {
            most.is_none_or(|most| least <= most) && below.is_none_or(|below| least < below)
        };
        if !least.is_none_or(fits) {
            return ValueLimits::default();
        }
        ValueLimits {
            least: least.map(&write),
            most: most.map(&write),
            below: below.map(&write),
        }
    }
}

/// Returns a number without a fraction as a whole one, and nothing for one that is none.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "`as` takes the nearest number that `i128` can hold, and the limits of the type cut it further"
)]
fn to_whole(number: f64) -> Option<i128> {
    number.is_finite().then_some(number as i128)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a limit of a fraction with so many digits cannot be exact"
)]
fn whole_as_fraction(number: i128) -> f64 {
    number as f64
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "it lies between the ends of `f32`, and the nearest one is meant"
)]
fn as_f32(number: f64) -> f32 {
    number as f32
}

fn text(number: impl ToString) -> SceneText {
    number.to_string().into()
}
