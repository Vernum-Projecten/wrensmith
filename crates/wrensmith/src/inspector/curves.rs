// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The ready curves of Bevy, for how something moves. Each has a picture in its list.

use gpui_kit::{App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, Styled, canvas, point};

use crate::bevy_names::{Curve, curves};
use crate::theme::scaled;

const WIDTH: f32 = 32.;
const HEIGHT: f32 = 20.;
const LINE: f32 = 1.5;

/// Some curves go above their end and come back, and that has to stay in the picture. Others swing so wide that the picture
/// cuts them.
const LEAST: f32 = -0.4;
const MOST: f32 = 1.4;

/// Returns a curve when the choice is one.
pub(super) fn curve(of: &str, name: &str) -> Option<&'static Curve> {
    if of != crate::bevy_names::CURVE {
        return None;
    }
    curves().iter().find(|curve| curve.name == name)
}

/// Puts the usual curves first, as the list of Bevy has them.
pub(super) fn place(of: &str, name: &str) -> usize {
    if of != crate::bevy_names::CURVE {
        return 0;
    }
    let place = curves().iter().position(|curve| curve.name == name);
    place.unwrap_or(usize::MAX)
}

/// Draws how a curve goes, from the start at the left to the end at the right.
pub(super) fn picture(curve: &'static Curve, colour: Hsla, cx: &App) -> impl IntoElement + use<> {
    let line = scaled(LINE, cx);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let mut points = points(curve, bounds).into_iter();
            let mut path = PathBuilder::stroke(line);
            if let Some(first) = points.next() {
                path.move_to(first);
            }
            for next in points {
                path.line_to(next);
            }
            match path.build() {
                Ok(path) => window.paint_path(path, colour),
                Err(error) => tracing::warn!(%error, "a curve has no picture"),
            }
        },
    )
    .w(scaled(WIDTH, cx))
    .h(scaled(HEIGHT, cx))
    .flex_shrink_0()
}

fn points(curve: &Curve, within: Bounds<Pixels>) -> Vec<Point<Pixels>> {
    let count = curve.goes.len().saturating_sub(1).max(1);
    let step = within.size.width / u16::try_from(count).map_or(1., f32::from);
    let mut x = within.left();
    let each = curve.goes.iter().map(|part| {
        let up = (part.clamp(LEAST, MOST) - LEAST) / (MOST - LEAST);
        let at = point(x, within.bottom() - within.size.height * up);
        x += step;
        at
    });
    each.collect()
}

#[cfg(test)]
mod tests {
    use super::super::content::{self, Field};
    use super::super::sample;
    use super::{LEAST, MOST, curve, place};
    use crate::bevy_names::{CURVE, choice, curves};

    #[test]
    fn every_curve_has_a_picture_that_stays_inside() {
        assert!(curves().len() > 30, "{}", curves().len());
        for (at, curve) in curves().iter().enumerate() {
            assert_eq!(curve.goes.len(), 33, "{}", curve.name);
            let inside = at > place(CURVE, "Steps")
                || curve.goes.iter().all(|part| (LEAST..=MOST).contains(part));
            assert!(inside, "{}", curve.name);
        }
        assert!(curve("village::Roof", "Linear").is_none());
    }

    /// The field of a component of a game has the curves with their pictures.
    #[test]
    fn a_curve_of_a_game_is_a_choice_with_pictures() {
        let types = sample::types();
        let (mut content, mut values) = sample::thing(1);
        content.parts.clear();
        values.parts = sample::door();
        let content = content::content(&content, Some(&values), &types);
        let row = content.parts.first().and_then(|part| part.rows.first());
        let Some(Field::Choice {
            of, choices, now, ..
        }) = row.map(|row| &row.field)
        else {
            panic!("no choice: {row:?}");
        };
        assert_eq!(now, "CubicInOut");
        for (name, _) in choices {
            assert!(curve(of, name).is_some(), "{name}");
        }
    }

    #[test]
    fn the_usual_curves_stand_first_with_our_names() {
        assert_eq!(place(CURVE, "Linear"), 0);
        assert_eq!(choice(CURVE, "CubicInOut").0, "Soft both");
        assert_eq!(choice(CURVE, "SineIn").0, "Sine in");
        assert!(place(CURVE, "QuadraticIn") > place(CURVE, "Steps"));
    }
}
