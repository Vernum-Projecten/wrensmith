// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Values between the form of a scene file and the form in which a person reads and types them.

use glam::{DQuat, DVec3, EulerRot};
use gpui_kit::SharedString;
use gpui_kit::base::step_value;
use gpui_kit::component::Colorize;
use gpui_kit::component::input::StepAction;
use gpui_kit::{Hsla, Rgba};
use wrensmith_bsn::{Fields, Limits, ValueKind, quote, read_value};
use wrensmith_link::message::ValueLimits;
use wrensmith_project::{colours, shapes};

use super::light::{Light, light_of, times_for_person};
use super::sums;
use crate::language::Text;

/// A type of numbers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Number {
    Whole,
    Single,
    Double,
    /// A length of time in seconds.
    Time,
}

impl Number {
    /// Returns what a type is called `name` in Rust.
    pub(super) fn of(name: &str) -> Self {
        match name {
            "f32" => Self::Single,
            "f64" => Self::Double,
            _ => Self::Whole,
        }
    }
}

/// How many of the unit that a person reads make one of the file.
pub(super) fn of_one(unit: Option<&str>) -> f64 {
    match unit {
        // Bevy has angles in radians, and shares from 0 to 1.
        Some("deg") => 180. / std::f64::consts::PI,
        Some("%") => 100.,
        // The file has metres.
        Some("km") => 0.001,
        _ => 1.,
    }
}

/// Why something that a person typed is no value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum NoValue {
    Number,
    WholeNumber,
    Colour,
    Share,
    Turn,
    /// A number of a colour, or how many times its light is there.
    Part {
        least: f32,
        most: f32,
    },
}

impl NoValue {
    pub(super) fn words(self) -> SharedString {
        let words = match self {
            Self::Part { least, most } => {
                let [least, most] = [least, most].map(times_for_person);
                let words = Text::new("inspector.colour_parts.wrong");
                return words.with(&[("least", &least), ("most", &most)]);
            }
            Self::Colour => Text::new("inspector.refused.no_colour"),
            Self::Number => Text::new("inspector.refused.no_number"),
            Self::Turn => Text::new("inspector.refused.no_turn"),
            Self::Share => Text::new("inspector.refused.no_share"),
            Self::WholeNumber => Text::new("inspector.refused.no_whole_number"),
        };
        words.into()
    }
}

/// Returns what stands before a number beside others, such as `X`. The name is the way to it in the file.
///
/// Bevy keeps some colours as `x`, `y` and `z`, and our list of Bevy calls that unit `rgb`.
pub(super) fn letter_of(name: &str, unit: Option<&str>) -> String {
    let letter = match (unit, name) {
        (Some("rgb"), "x") => "r",
        (Some("rgb"), "y") => "g",
        (Some("rgb"), "z") => "b",
        _ => name,
    };
    letter.to_uppercase()
}

/// Returns the sign of a unit beside a number.
pub(super) fn sign_of(unit: &str) -> &str {
    if unit == "deg" { "°" } else { unit }
}

/// Returns a typed number as Rust reads it: with a point for a comma, a hyphen for the longer sign of minus, and
/// without the unit of its field. A sum becomes its result. With a point and a comma, or with two commas, nobody knows
/// which number it is.
pub(super) fn plain(typed: &str, unit: Option<&str>) -> Option<String> {
    let typed = typed.trim().replace('\u{2212}', "-");
    let sign = unit.map(sign_of);
    let short = sign.and_then(|sign| typed.strip_suffix(sign));
    let short = short.unwrap_or(&typed).trim_end();
    // A number by itself keeps every digit.
    let is_sum = |typed: &str| typed.contains(['+', '-', '*', '/', '(', '×', '÷']);
    if short.parse::<f64>().is_err()
        && is_sum(short)
        && let Some(result) = sums::work_out(&typed, sign)
    {
        return Some(result.to_string());
    }
    let typed = short;
    match typed.matches(',').count() {
        0 => Some(typed.to_owned()),
        1 if !typed.contains('.') => Some(typed.replace(',', ".")),
        _ => None,
    }
}

/// Returns a typed number one higher or lower. Nothing changes when the text is no number, or is so large that one
/// makes no difference.
pub(super) fn one_step(typed: &str, unit: Option<&str>, action: StepAction) -> Option<String> {
    let typed = plain(typed, unit)?;
    // A fraction has too few digits for the large whole numbers.
    if let Ok(whole) = typed.parse::<i128>() {
        let next = match action {
            StepAction::Increment => whole.checked_add(1),
            StepAction::Decrement => whole.checked_sub(1),
        };
        return next.map(|next| next.to_string());
    }
    if read_number(&typed).is_none() && !typed.is_empty() {
        return None;
    }
    step_value(&typed, action, 1., None, None)
}

/// Returns a number from [`plain`] as a scene file writes it, inside the limits.
///
/// A fraction is never longer than its type holds, so that the field shows what the file has. `of_one` says how many
/// of the typed unit make one of the file.
pub(super) fn number_for_file(
    typed: &str,
    number: Number,
    of_one: f64,
    limits: &ValueLimits,
) -> Result<String, NoValue> {
    let typed = typed.trim();
    if number == Number::Whole {
        let whole: i128 = typed.parse().map_err(|_no| NoValue::WholeNumber)?;
        let limit = |text: &Option<wrensmith_link::message::SceneText>| -> Option<i128> {
            text.as_ref()?.as_str().parse().ok()
        };
        let most = limit(&limits.most)
            .into_iter()
            .chain(limit(&limits.below).map(|below| below.saturating_sub(1)))
            .min();
        let whole = most.map_or(whole, |most| whole.min(most));
        let whole = limit(&limits.least).map_or(whole, |least| whole.max(least));
        return Ok(whole.to_string());
    }
    let fraction = read_number(typed).ok_or(NoValue::Number)? / of_one;
    let limit = |text: &Option<wrensmith_link::message::SceneText>| -> Option<f64> {
        read_number(text.as_ref()?.as_str())
    };
    let least = limit(&limits.least);
    let fraction = limit(&limits.most).map_or(fraction, |most| fraction.min(most));
    let fraction = least.map_or(fraction, |least| fraction.max(least));
    let fraction = if number == Number::Time {
        fraction.clamp(0., LONGEST)
    } else {
        fraction
    };
    let text = written(fraction, number).ok_or(NoValue::Number)?;
    Ok(text)
}

/// Says which limit a typed number went past, when the file gets that limit for it.
pub(super) fn beyond(
    typed: &str,
    number: Number,
    of_one: f64,
    limits: &ValueLimits,
) -> Option<SharedString> {
    let inside = number_for_file(typed, number, of_one, limits).ok()?;
    let free = number_for_file(typed, number, of_one, &ValueLimits::default()).ok()?;
    let is_below = typed.trim().starts_with('-') && number == Number::Time;
    if inside == free && !is_below {
        return None;
    }
    let shown = number_for_person(&inside, number, of_one);
    let [asked, given] = [typed, &shown].map(read_number);
    let words = if asked? < given? {
        Text::new("inspector.at_least")
    } else {
        Text::new("inspector.at_most")
    };
    Some(words.with(&[("number", &shown)]))
}

/// Whether the ends of a range go up, and stay from 0 to 1.
pub(super) fn is_share(ends: &[String]) -> bool {
    let all: Vec<f64> = ends.iter().filter_map(|end| read_number(end)).collect();
    all.is_sorted() && all.iter().all(|end| (0. ..=1.).contains(end))
}

/// What is smaller than this is left over from arithmetic, such as the -4.371139e-8 of a rotation.
const LEFT_OVER: f64 = 1e-6;

/// Returns a number of a scene file as a person reads it: without needless zeros and without an exponent, and in the
/// unit that `of_one` is for.
pub(super) fn number_for_person(text: &str, number: Number, of_one: f64) -> String {
    let value = match number {
        Number::Time => {
            return read_time(text).map_or_else(|| text.to_owned(), |it| it.to_string());
        }
        Number::Whole => None,
        _ => read_number(text),
    };
    let Some(value) = value else {
        return text.to_owned();
    };
    if of_one > 1. {
        return rounded(value * of_one);
    }
    if of_one < 1. {
        // To the millimetre.
        return (((value * of_one * 1e6).round() / 1e6) + 0.).to_string();
    }
    if value.abs() < LEFT_OVER {
        return "0".to_owned();
    }
    // The digits of a single are fewer, and each form gives the same number back.
    let single = text.trim().replace('_', "").parse::<f32>().ok();
    match single.filter(|_| number == Number::Single) {
        Some(single) => single.to_string(),
        None => value.to_string(),
    }
}

/// A longer time, about 3,000 years, has no use, and a fraction has too few digits for it.
const LONGEST: f64 = 1e11;

/// Returns the seconds of a length of time in a scene file.
pub(super) fn read_time(text: &str) -> Option<f64> {
    let ValueKind::Type { fields, .. } = read_value(text, Limits::default()).ok()?.kind else {
        return None;
    };
    let Fields::Named { values, .. } = fields else {
        return None;
    };
    let number = |name: &str| {
        let mut all = values.iter();
        let found = all.find(|it| it.name == name);
        found.map_or(Some(0.), |it| read_number(it.value.text))
    };
    Some(number("secs")? + number("nanos")? / 1e9)
}

/// Returns both ends of a range in a scene file.
pub(super) fn ends_of(text: &str) -> Option<[String; 2]> {
    match read_value(text, Limits::default()).ok()?.kind {
        ValueKind::Range { from, to, .. } => Some([from, to].map(|end| end.text.to_owned())),
        _ => None,
    }
}

/// Returns what a number in the form of a scene file is.
pub(super) fn read_number(text: &str) -> Option<f64> {
    let plain = text.trim().replace('_', "");
    plain.parse().ok().filter(|value: &f64| value.is_finite())
}

fn written(value: f64, number: Number) -> Option<String> {
    match number {
        Number::Single => {
            let single: f32 = value.to_string().parse().ok()?;
            single.is_finite().then(|| format!("{single:?}"))
        }
        Number::Time => {
            // A fraction has no more digits than these for the time of a person.
            let text = format!("{value:.9}");
            let (seconds, rest) = text.split_once('.')?;
            let rest: u32 = rest.parse().ok()?;
            Some(format!(
                "core::time::Duration {{ secs: {seconds}, nanos: {rest} }}"
            ))
        }
        Number::Double | Number::Whole => Some(format!("{value:?}")),
    }
}

/// Writes a number that came out of arithmetic, so that 90 degrees stay 90.
fn rounded(value: f64) -> String {
    let rounded = (value * 100.).round() / 100.;
    // There is no -0 for a person.
    (rounded + 0.).to_string()
}

/// The order in which the three turns happen, which is the one of the usual editors: around Y first.
const ORDER: EulerRot = EulerRot::YXZ;

/// Returns the degrees around X, Y and Z of a rotation with these x, y, z and w.
pub(super) fn degrees_of(turn: [f64; 4]) -> [f64; 3] {
    let turn = DQuat::from_array(turn);
    let turn = if turn.is_finite() && turn.length_squared() > 0. {
        turn.normalize()
    } else {
        DQuat::IDENTITY
    };
    let (y, x, z) = turn.to_euler(ORDER);
    [x, y, z].map(f64::to_degrees)
}

/// Returns degrees as a person reads them.
pub(super) fn degrees_for_person(degrees: [f64; 3]) -> [String; 3] {
    degrees.map(rounded)
}

/// Returns x, y, z and w for degrees around X, Y and Z, as a scene file writes them.
pub(super) fn turn_for_file(degrees: [f64; 3]) -> Option<[String; 4]> {
    let angles = DVec3::from_array(degrees.map(f64::to_radians));
    let turn = DQuat::from_euler(ORDER, angles.y, angles.x, angles.z).normalize();
    let [x, y, z, w] = turn
        .to_array()
        .map(|part| written(part + 0., Number::Single));
    Some([x?, y?, z?, w?])
}

/// Returns four numbers that are a rotation, as a scene file writes them. Together they make 1, whatever somebody
/// typed. Four times 0 is no rotation.
pub(super) fn four_for_file(four: [f64; 4]) -> Option<[String; 4]> {
    let turn = DQuat::from_array(four);
    let length = turn.length();
    if !length.is_finite() || length == 0. {
        return None;
    }
    let turn = turn.normalize();
    let [x, y, z, w] = turn
        .to_array()
        .map(|part| written(part + 0., Number::Single));
    Some([x?, y?, z?, w?])
}

/// Returns what stands inside the quotes of a text in a scene file.
pub(super) fn text_for_person(text: &str) -> Option<String> {
    match read_value(text, Limits::default()).ok()?.kind {
        ValueKind::Text(inside) => Some(inside.into_owned()),
        _ => None,
    }
}

pub(super) fn text_for_file(text: &str) -> String {
    quote(text)
}

/// Returns a colour for the screen from a kind of colour in Bevy and its numbers. Returns nothing for a kind that
/// we do not know.
pub(super) fn colour_for_person(kind: &str, numbers: &[f64]) -> Option<Light> {
    let &[a, b, c, alpha] = numbers else {
        return None;
    };
    if matches!(kind, "LinearRgba" | "Srgba")
        && [a, b, c].iter().any(|part| *part > 1.)
        && (0. ..=1.).contains(&alpha)
    {
        let amounts = [a, b, c].map(single);
        let amounts = if kind == "Srgba" {
            light_of(amounts)
        } else {
            amounts
        };
        return Light::of_amounts(amounts, single(alpha));
    }
    let parts = match kind {
        "LinearRgba" => [of_linear(a), of_linear(b), of_linear(c), alpha],
        "Hsla" => [a / 360., b, c, alpha],
        "Srgba" => [a, b, c, alpha],
        _ => return None,
    };
    if !parts.iter().all(|part| (0. ..=1.).contains(part)) {
        return None;
    }
    let [a, b, c, alpha] = parts.map(single);
    let colour = match kind {
        "Hsla" => Hsla {
            h: a,
            s: b,
            l: c,
            a: alpha,
        },
        _ => Rgba {
            r: a,
            g: b,
            b: c,
            a: alpha,
        }
        .into(),
    };
    Some(colour.into())
}

/// Returns the colour that a value in a scene file is, where [`colour_for_person`] knows its kind.
pub(crate) fn colour_in_file(text: &str) -> Option<Hsla> {
    Some(glow_in_file(text)?.colour)
}

fn glow_in_file(text: &str) -> Option<Light> {
    let mut value = read_value(text, Limits::default()).ok()?;
    loop {
        let ValueKind::Type { path, fields } = value.kind else {
            return None;
        };
        match fields {
            // `Color::Srgba(Srgba { … })`
            Fields::Listed { mut values, .. } if values.len() == 1 => value = values.pop()?.value,
            Fields::Named { values, .. } => {
                let path = path.type_path();
                let kind = path.rsplit("::").next()?;
                let wanted = match kind {
                    "Hsla" => ["hue", "saturation", "lightness", "alpha"],
                    _ => ["red", "green", "blue", "alpha"],
                };
                let numbers = wanted.map(|name| {
                    let field = values.iter().rfind(|value| value.name == name)?;
                    field.value.text.parse::<f64>().ok()
                });
                let numbers = numbers.into_iter().collect::<Option<Vec<f64>>>()?;
                return colour_for_person(kind, &numbers);
            }
            _ => return None,
        }
    }
}

/// Returns a colour as a scene file writes it.
pub(super) fn colour_for_file(light: Light) -> String {
    let Rgba { r, g, b, a } = light.colour.into();
    if light.has_glow() {
        // Times are about amounts of light, which this kind of colour has.
        let [red, green, blue] = light.amounts();
        return format!(
            "bevy_color::color::Color::LinearRgba(bevy_color::linear_rgba::LinearRgba {{ red: {red:?}, \
             green: {green:?}, blue: {blue:?}, alpha: {a:?} }})"
        );
    }
    format!(
        "bevy_color::color::Color::Srgba(bevy_color::srgba::Srgba {{ red: {r:?}, green: {g:?}, blue: {b:?}, \
         alpha: {a:?} }})"
    )
}

/// The material in a file of ours, as Bevy names it.
const IN_FILE: &str = "#Material0/std";

/// The grey of the material that all simple shapes begin with.
const OF_SHAPES: [u8; 3] = [0xcb; 3];

/// Returns the colour of a simple shape by the path of its material. Any other material has more than a colour.
pub(super) fn colour_of_material(path: &str) -> Option<Hsla> {
    let file = path.strip_suffix(IN_FILE)?;
    colour_of_shape(if file == shapes::FILE_IN_ASSETS {
        OF_SHAPES
    } else {
        colours::colour_of(file)?
    })
}

pub(super) fn colour_of_shape([red, green, blue]: [u8; 3]) -> Option<Hsla> {
    let part = |part: u8| f64::from(part) / 255.;
    Some(colour_for_person("Srgba", &[part(red), part(green), part(blue), 1.])?.colour)
}

/// Returns red, green and blue of a colour. A shape lets nothing through, so the rest is left out.
pub(super) fn red_green_blue(colour: Hsla) -> Option<[u8; 3]> {
    let digits = colour.to_hex();
    let number = u32::from_str_radix(digits.trim_start_matches('#').get(..6)?, 16).ok()?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some([red, green, blue])
}

/// Returns the path of the material in a file, as a scene writes it.
pub(super) fn material_for_file(file: &str) -> String {
    text_for_file(&format!("{file}{IN_FILE}"))
}

/// Returns the strength that a screen gets for an amount of light, as sRGB has it.
fn of_linear(light: f64) -> f64 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        light.powf(1. / 2.4).mul_add(1.055, -0.055)
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the screen needs no more digits, and the number lies between 0 and 1"
)]
const fn single(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn limits(least: &str, most: &str) -> ValueLimits {
        ValueLimits {
            least: Some(least.into()),
            most: Some(most.into()),
            below: None,
        }
    }

    #[test]
    fn a_sum_is_a_number_and_a_number_keeps_its_digits() {
        let unit = Some("deg");
        for (typed, number) in [
            ("90/2", "45"),
            ("90°/2", "45"),
            ("1,5*2", "3"),
            ("-5", "-5"),
            ("\u{2212}5 - 1", "-6"),
            ("1e-3", "1e-3"),
            ("0.10", "0.10"),
            ("18446744073709551615", "18446744073709551615"),
            ("a-b", "a-b"),
        ] {
            assert_eq!(plain(typed, unit).as_deref(), Some(number), "{typed}");
        }
        assert_eq!(plain("1,5,2", unit), None);
    }

    /// Bevy takes only four numbers that make 1 together.
    #[test]
    fn four_numbers_become_a_rotation() {
        let four = four_for_file([0., 2., 0., 0.]).unwrap();
        assert_eq!(four, ["0.0", "1.0", "0.0", "0.0"]);
        let half = four_for_file([1., 1., 1., 1.]).unwrap();
        assert_eq!(half, ["0.5"; 4]);
        assert_eq!(four_for_file([0.; 4]), None);
        assert_eq!(four_for_file([1e200, 0., 0., 1.]), None);
    }

    #[test]
    fn a_typed_number_becomes_one_of_the_file() {
        let none = ValueLimits::default();
        let file = |typed, number| number_for_file(typed, number, 1., &none);
        assert_eq!(file(" 2 ", Number::Single).unwrap(), "2.0");
        assert_eq!(file("0.1", Number::Single).unwrap(), "0.1");
        assert_eq!(file("0.12345678901", Number::Single).unwrap(), "0.12345679");
        assert_eq!(
            file("0.12345678901", Number::Double).unwrap(),
            "0.12345678901"
        );
        assert_eq!(file("-7", Number::Whole).unwrap(), "-7");
        assert_eq!(file("2.5", Number::Whole), Err(NoValue::WholeNumber));
        for wrong in ["", "a", "1e999", "NaN", "inf"] {
            assert_eq!(file(wrong, Number::Single), Err(NoValue::Number));
        }
        assert_eq!(file("1e39", Number::Single), Err(NoValue::Number));
    }

    #[test]
    fn a_number_past_its_limits_says_which_one() {
        let say = |typed: &str, number, of_one, limits: &ValueLimits| {
            beyond(typed, number, of_one, limits).map(|words| words.to_string())
        };
        let some = |words: &str| Some(words.to_owned());
        let edge = limits("0.0", "1.5707");
        let degree = of_one(Some("deg"));
        assert_eq!(
            say("95", Number::Single, degree, &edge),
            some("At most 89.99.")
        );
        assert_eq!(
            say("-5", Number::Single, degree, &edge),
            some("At least 0.")
        );
        assert_eq!(say("45", Number::Single, degree, &edge), None);
        assert_eq!(
            say("300", Number::Whole, 1., &limits("1", "255")),
            some("At most 255.")
        );
        let none = ValueLimits::default();
        assert_eq!(say("-2", Number::Time, 1., &none), some("At least 0."));
        assert_eq!(say("-2", Number::Single, 1., &none), None);
    }

    #[test]
    fn a_number_stays_inside_its_limits() {
        let share = limits("0.0", "1.0");
        let file = |typed| number_for_file(typed, Number::Single, 1., &share).unwrap();
        assert_eq!([file("7"), file("-1"), file("0.5")], ["1.0", "0.0", "0.5"]);
        let few = ValueLimits {
            below: Some("10".into()),
            ..limits("1", "20")
        };
        let file = |typed| number_for_file(typed, Number::Whole, 1., &few).unwrap();
        assert_eq!([file("15"), file("0")], ["9", "1"]);
    }

    #[test]
    fn a_unit_has_numbers_for_people() {
        for (unit, typed, in_file) in [
            ("deg", "60", "1.0471976"),
            ("%", "20", "0.2"),
            ("km", "6360", "6360000.0"),
            ("km", "0.0125", "12.5"),
        ] {
            let of_one = of_one(Some(unit));
            let share = limits("0.0", if unit == "km" { "1e9" } else { "1.5" });
            let file = number_for_file(typed, Number::Single, of_one, &share).unwrap();
            assert_eq!(file, in_file);
            assert_eq!(number_for_person(&file, Number::Single, of_one), typed);
        }
        let plain = |text| number_for_person(text, Number::Single, 1.);
        assert_eq!([plain("2.0"), plain("2.50")], ["2", "2.5"]);
        for nothing in ["0.0", "-0.0", "-4.371139e-8", "-0.00000004371139"] {
            assert_eq!(plain(nothing), "0");
        }
    }

    #[test]
    fn a_rotation_is_read_in_degrees() {
        let read = |turn| degrees_for_person(degrees_of(turn));
        assert_eq!(read([0., 0., 0., 1.]), ["0", "0", "0"]);
        let half = std::f64::consts::FRAC_1_SQRT_2;
        assert_eq!(read([0., half, 0., half]), ["0", "90", "0"]);
        // This is no rotation.
        assert_eq!(read([0.; 4]), ["0", "0", "0"]);
        assert_eq!(
            turn_for_file([0.; 3]).unwrap(),
            ["0.0", "0.0", "0.0", "1.0"]
        );
    }

    #[test]
    fn a_small_or_large_number_has_no_exponent() {
        for (text, number, shown) in [
            ("-1.5e-5", Number::Single, "-0.000015"),
            ("1e16", Number::Single, "10000000000000000"),
            ("1.5e-5", Number::Double, "0.000015"),
        ] {
            assert_eq!(number_for_person(text, number, 1.), shown);
            let none = ValueLimits::default();
            let back = number_for_file(shown, number, 1., &none).unwrap();
            assert_eq!(read_number(&back), read_number(text), "{text}");
        }
    }

    #[test]
    fn a_material_of_ours_has_a_colour() {
        for colour in [[0xff, 0x88, 0], [0, 0, 0], [1, 2, 3], [0x12, 0x34, 0x56]] {
            let file = colours::file(colour);
            let shown = colour_of_material(&format!("{file}#Material0/std")).unwrap();
            assert_eq!(red_green_blue(shown), Some(colour));
            assert_eq!(red_green_blue(shown.opacity(0.5)), Some(colour));
        }
        assert!(colour_of_material("models/shapes.gltf#Material0/std").is_some());
        for other in [
            "models/fox.glb#Material0/std",
            "materials/ff8800.gltf#Material1/std",
        ] {
            assert!(colour_of_material(other).is_none(), "{other}");
        }
    }

    #[test]
    fn a_number_is_read_as_people_write_it() {
        for (typed, unit, number) in [
            (" 1,5 ", None, "1.5"),
            ("\u{2212}5", None, "-5"),
            ("90°", Some("deg"), "90"),
            ("1.5 m", Some("m"), "1.5"),
            ("1.5m", Some("m"), "1.5"),
            ("20 %", Some("%"), "20"),
        ] {
            assert_eq!(plain(typed, unit).as_deref(), Some(number), "{typed}");
        }
        for typed in ["1.000,5", "1,000.5", "1,000,000"] {
            assert_eq!(plain(typed, None), None, "{typed}");
        }
        let other = plain("5 km", Some("m")).unwrap();
        assert_eq!(read_number(&other), None, "it is another unit");
    }

    #[test]
    fn a_step_keeps_all_digits() {
        let up = |typed| one_step(typed, None, StepAction::Increment);
        assert_eq!(up("9007199254740993").as_deref(), Some("9007199254740994"));
        assert_eq!(up("1,5").as_deref(), Some("2.5"));
        assert_eq!(
            one_step("0", None, StepAction::Decrement).as_deref(),
            Some("-1")
        );
        assert_eq!(up("1.000,5"), None);
        assert_eq!(up("a lot"), None);
    }

    #[test]
    fn a_colour_goes_to_the_screen_and_back() {
        let red = colour_for_person("Srgba", &[1., 0., 0., 1.]).unwrap();
        assert!(colour_for_file(red).contains("red: 1.0, green: 0.0, blue: 0.0, alpha: 1.0"));
        let linear = colour_for_person("LinearRgba", &[1., 0., 0., 1.]).unwrap();
        assert_eq!(linear, red);
        for (kind, numbers) in [
            ("LinearRgba", [4., 0.5, 0.25, 0.5]),
            ("Srgba", [1.5, 0.2, 0., 1.]),
        ] {
            let glow = colour_for_person(kind, &numbers).unwrap();
            assert!(glow.has_glow());
            let text = colour_for_file(glow);
            assert!(text.contains("LinearRgba"), "{text}");
            let back = glow_in_file(&text).unwrap();
            assert!(back.looks_like(glow), "{back:?} {glow:?}");
        }
        assert_eq!(colour_for_person("LinearRgba", &[4., -1., 0., 1.]), None);
        assert_eq!(colour_for_person("Oklcha", &[0.5; 4]), None);
    }

    proptest! {
        /// The same rotation comes out of the degrees, also when those are others.
        #[test]
        fn degrees_mean_the_same_rotation(x in -720.0..720.0, y in -720.0..720.0, z in -720.0..720.0) {
            let turn = |degrees| {
                turn_for_file(degrees).unwrap().map(|part| read_number(&part).unwrap())
            };
            let typed = turn([x, y, z]);
            let again = turn(degrees_of(typed));
            let same = DQuat::from_array(typed).dot(DQuat::from_array(again)).abs();
            prop_assert!(same > 0.999_999, "{same}");
        }

        #[test]
        fn a_text_comes_back(text: String) {
            prop_assert_eq!(text_for_person(&text_for_file(&text)), Some(text));
        }
    }

    #[test]
    fn a_length_of_time_is_read_in_seconds() {
        let text = "core::time::Duration { secs: 1, nanos: 500000000 }";
        assert_eq!(number_for_person(text, Number::Time, 1.), "1.5");
        let written =
            |typed: &str| number_for_file(typed, Number::Time, 1., &ValueLimits::default());
        assert_eq!(written("1.5").as_deref(), Ok(text));
        let nothing = "core::time::Duration { secs: 0, nanos: 0 }";
        assert_eq!(
            written("-3").as_deref(),
            Ok(nothing),
            "no time is shorter than none"
        );
        assert!(written("soon").is_err());
    }

    #[test]
    fn a_range_has_two_ends() {
        let ends = ends_of("2.0..8.5").unwrap();
        assert_eq!(ends, ["2.0", "8.5"]);
        assert_eq!(ends_of("2.0"), None);
    }
}
