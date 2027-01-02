// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The mark that shows where the axes of the world point. A click on a letter looks along that axis, and a click on
//! the ball without one from behind.

use gpui_kit::base::TestSupportExt;
use gpui_kit::{
    Context, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels,
    Point, Role, StatefulInteractiveElement, Styled, Window, canvas, div, point, rgb,
};
use wrensmith_link::message::{CameraMove, ViewSide};

use super::sides;
use crate::engine::Eye;
use crate::pieces::tip;
use crate::scenes::view::{KEY_CONTEXT, SceneView};
use crate::theme::{TextSizes, scaled};

/// How large the mark is, in the pixels of the designs.
const SIZE: f32 = 70.;
/// How large the ball with a letter is. Each other ball has as much room for the pointer.
const BALL: f32 = 18.;
/// How large the ball without one is.
const SMALL: f32 = 12.;
/// How far from the middle it lies. A ball with a letter is at 1.
const BEHIND: f32 = -0.8;

type Vector = [f32; 3];

fn cross(a: Vector, b: Vector) -> Vector {
    let ([ax, ay, az], [bx, by, bz]) = (a, b);
    [
        ay.mul_add(bz, -(az * by)),
        az.mul_add(bx, -(ax * bz)),
        ax.mul_add(by, -(ay * bx)),
    ]
}

fn dot(a: Vector, b: Vector) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Returns a direction with the length 1, or nothing when it has none.
fn unit(a: Vector) -> Option<Vector> {
    let length = dot(a, a).sqrt();
    (length > 1e-4).then(|| a.map(|part| part / length))
}

/// Where X, Y and Z end in the mark: to the right, down, and towards the person, from -1 to 1.
fn ends(eye: Eye) -> [Vector; 3] {
    let ([x, y, z], [to_x, to_y, to_z]) = (eye.stand.at.get(), eye.stand.target.get());
    let back = unit([x - to_x, y - to_y, z - to_z]).unwrap_or([0., 0., 1.]);
    let right = unit(eye.right.get()).unwrap_or([1., 0., 0.]);
    let up = cross(back, right);
    let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    axes.map(|axis| [dot(axis, right), -dot(axis, up), dot(axis, back)])
}

struct Axis {
    letter: &'static str,
    colour: Hsla,
    side: ViewSide,
    behind: ViewSide,
}

/// Returns the axes in the colours of the lines on the ground, which the engine draws in every theme.
#[expect(
    clippy::disallowed_methods,
    reason = "the picture of the engine has these colours too"
)]
fn axes() -> [Axis; 3] {
    let axis = |letter, colour, side, behind| Axis {
        letter,
        colour: rgb(colour).into(),
        side,
        behind,
    };
    [
        axis("X", 0x00df_2a2a, ViewSide::Right, ViewSide::Left),
        axis("Y", 0x004a_de80, ViewSide::Top, ViewSide::Bottom),
        axis("Z", 0x0030_72f0, ViewSide::Front, ViewSide::Back),
    ]
}

/// Returns the edge of each line and ball, and what the pointer makes of it. The picture can have any colour.
#[expect(
    clippy::disallowed_methods,
    reason = "they lie over the picture of a scene and not over the theme"
)]
fn edges() -> (Hsla, Hsla) {
    let dark: Hsla = rgb(0x000a_0a0a).into();
    (dark, rgb(0x00ff_ffff).into())
}

struct Ball {
    letter: Option<&'static str>,
    colour: Hsla,
    side: ViewSide,
    id: &'static str,
    at: Vector,
}

/// Draws the axes as the camera sees them.
pub(super) fn mark(eye: Eye, now: ViewSide, cx: &Context<SceneView>) -> impl IntoElement + use<> {
    let ends = ends(eye);
    let lines: Vec<_> = axes().iter().map(|axis| axis.colour).zip(ends).collect();
    let balls = axes().into_iter().zip(ends).flat_map(|(axis, end)| {
        let Axis {
            letter,
            colour,
            side,
            behind,
        } = axis;
        let (id, id_behind) = match side {
            ViewSide::Right => ("axis-x", "axis-x-behind"),
            ViewSide::Top => ("axis-y", "axis-y-behind"),
            _ => ("axis-z", "axis-z-behind"),
        };
        // The one that points at the person lies over the other, and leads to it.
        let [to, to_behind] = if now == side || now == behind {
            [behind, side]
        } else {
            [side, behind]
        };
        [
            Ball {
                letter: Some(letter),
                colour,
                side: to,
                id,
                at: end,
            },
            Ball {
                letter: None,
                colour,
                side: to_behind,
                id: id_behind,
                at: end.map(|way| way * BEHIND),
            },
        ]
    });
    let mut balls: Vec<_> = balls.collect();
    // The nearest one lies on top.
    balls.sort_by(|one, other| {
        let ([.., one], [.., other]) = (one.at, other.at);
        one.total_cmp(&other)
    });
    let drawn = canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let reach = scaled((SIZE - BALL) / 2., cx);
            let middle = bounds.center();
            let (edge, _) = edges();
            for (colour, [x, y, _]) in lines {
                let to = middle + point(reach * x, reach * y);
                line((middle, to), scaled(5., cx), edge.opacity(0.6), window);
                line((middle, to), scaled(3., cx), colour, window);
            }
        },
    );
    div()
        .id("axes-mark")
        .test_support()
        .relative()
        .flex_shrink_0()
        .size(scaled(SIZE, cx))
        .child(drawn.absolute().size_full())
        .children(balls.into_iter().map(|ball| show(&ball, cx)))
}

fn show(ball: &Ball, cx: &Context<SceneView>) -> impl IntoElement + use<> {
    let to = ball.side;
    let all = sides::all();
    let side = all.into_iter().find(|side| side.from == to);
    let (name, action) = side.map(|side| (side.name, side.action)).unzip();
    let name = name.map_or_default(gpui_kit::SharedString::from);
    let [x, y, _] = ball.at;
    let reach = (SIZE - BALL) / 2.;
    let place = |way: f32| scaled(way.mul_add(reach, reach), cx);
    let (edge, under_pointer) = edges();
    let shape = div().flex().items_center().justify_center().rounded_full();
    let shape = match ball.letter {
        Some(letter) => shape
            .size(scaled(BALL, cx))
            .bg(ball.colour)
            .border_1()
            .border_color(edge.opacity(0.6))
            .text_color(edge)
            .text_small()
            .font_weight(FontWeight::SEMIBOLD)
            .child(letter),
        None => shape
            .size(scaled(SMALL, cx))
            .bg(edge.opacity(0.6))
            .border_2()
            .border_color(ball.colour),
    };
    let tip_of = name.clone();
    div()
        .id(ball.id)
        .test_support()
        // The view behind it hears nothing of the pointer.
        .occlude()
        .group(ball.id)
        // The button of the sides is the same for the keyboard.
        .role(Role::Button)
        .aria_label(name)
        .absolute()
        .left(place(x))
        .top(place(y))
        .size(scaled(BALL, cx))
        .flex()
        .items_center()
        .justify_center()
        .child(shape.group_hover(ball.id, move |it| it.border_color(under_pointer)))
        .tooltip(move |window, cx| {
            let tip = tip(tip_of.clone());
            let tip = match &action {
                Some(action) => tip.action(action.as_ref(), Some(KEY_CONTEXT)),
                None => tip,
            };
            tip.build(window, cx)
        })
        .on_click(cx.listener(move |this, _, window, cx| {
            this.engine.update(cx, |engine, cx| {
                engine.move_camera(CameraMove::Side(to), cx);
            });
            // The next key belongs to the view.
            this.focus.focus(window, cx);
        }))
}

fn line(
    (from, to): (Point<Pixels>, Point<Pixels>),
    width: Pixels,
    colour: Hsla,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(width);
    path.move_to(from);
    path.line_to(to);
    // An axis that points at the person has no length.
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

#[cfg(test)]
mod tests {
    use wrensmith_link::message::{CameraStand, Position};

    use super::{Vector, ends};
    use crate::engine::Eye;

    fn seen_from(at: [f32; 3], right: [f32; 3]) -> [Vector; 3] {
        let place = |[x, y, z]: [f32; 3]| Position::new(x, y, z).unwrap();
        let stand = CameraStand {
            at: place(at),
            target: Position::default(),
        };
        let right = place(right);
        ends(Eye { stand, right }).map(|end| end.map(|part| part.round() + 0.))
    }

    #[test]
    fn the_axis_that_the_camera_looks_along_points_at_the_person() {
        // To the right, down, and towards the person.
        let front = seen_from([0., 0., 5.], [1., 0., 0.]);
        assert_eq!(front, [[1., 0., 0.], [0., -1., 0.], [0., 0., 1.]]);
        let top = seen_from([0., 5., 0.], [1., 0., 0.]);
        assert_eq!(top, [[1., 0., 0.], [0., 0., 1.], [0., 1., 0.]]);
        // Somebody turned around before looking straight down.
        let turned = seen_from([0., 5., 0.], [0., 0., -1.]);
        assert_eq!(turned, [[0., 1., 0.], [0., 0., 1.], [-1., 0., 0.]]);
    }
}
