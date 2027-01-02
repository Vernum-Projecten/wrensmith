// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The square with all shades of one hue. GPUI Kit 1.2.0 has none.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::{ActiveTheme, ThemeStyled};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, Bounds, Context, DragMoveEvent, Empty, Entity, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Pixels, Point, Render, Role,
    StatefulInteractiveElement, Styled, Window, canvas, div, linear_color_stop, linear_gradient,
    relative,
};

use super::chooser::Chooser;
use crate::language::Text;
use crate::theme::scaled;

/// The colours of the square are those that a person chooses from, so they belong to no theme.
const WHITE: Hsla = Hsla {
    h: 0.,
    s: 0.,
    l: 1.,
    a: 1.,
};
const BLACK: Hsla = Hsla { l: 0., ..WHITE };

const HEIGHT: f32 = 148.;
/// The ring around the chosen place.
const RING: f32 = 14.;

/// How far an arrow key goes, alone and with Shift.
const STEP: f32 = 0.01;
const LARGE_STEP: f32 = 0.1;

/// Marks the drag in the square. Nothing is drawn beside the pointer.
#[derive(Clone)]
struct DragPlace(gpui_kit::EntityId);

impl Render for DragPlace {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

pub(super) fn square(
    chooser: &Entity<Chooser>,
    colour: Hsla,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let now = chooser.read(cx);
    let [saturation, bright] = now.in_square(cx);
    let pure = Hsla {
        s: 1.,
        l: 0.5,
        a: 1.,
        ..colour
    };
    let layer = || div().absolute().inset_0().rounded(cx.theme().radius);
    let place = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let measured = Rc::clone(&place);
    let (presses, moves, keys) = (chooser.clone(), chooser.clone(), chooser.clone());
    let (id, focus) = (chooser.entity_id(), now.square.clone());
    let has_focus = focus.is_focused(window);
    let percent = |part: f32| format!("{:.0}", part * 100.);
    let ring = scaled(RING, cx);
    div()
        .id("square")
        .test_support()
        .role(Role::Slider)
        .aria_label(Text::new("inspector.colour_parts.square"))
        .aria_value(Text::new("inspector.colour_parts.square_now").with(&[
            ("saturation", &percent(saturation)),
            ("brightness", &percent(bright)),
        ]))
        .track_focus(&focus)
        .relative()
        .w_full()
        .h(scaled(HEIGHT, cx))
        .rounded(cx.theme().radius)
        .when(has_focus, |it| it.focus_ring_style(window, cx))
        .child(layer().bg(linear_gradient(
            90.,
            linear_color_stop(WHITE, 0.),
            linear_color_stop(pure, 1.),
        )))
        .child(layer().bg(linear_gradient(
            180.,
            linear_color_stop(BLACK.opacity(0.), 0.),
            linear_color_stop(BLACK, 1.),
        )))
        .child(
            canvas(move |bounds, _, _| measured.set(bounds), |_, (), _, _| {})
                .absolute()
                .inset_0(),
        )
        .child(
            div()
                .absolute()
                .left(relative(saturation))
                .top(relative(1. - bright))
                // At an edge all of it is still inside.
                .ml(-ring * saturation)
                .mt(-ring * (1. - bright))
                .size(ring)
                .rounded_full()
                .border_2()
                .border_color(WHITE)
                .bg(Hsla { a: 1., ..colour })
                .shadow_sm(),
        )
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            focus.focus(window, cx);
            let place = part_of(place.get(), event.position);
            presses.update(cx, |chooser, cx| chooser.point_at(place, window, cx));
        })
        .on_drag(DragPlace(id), |drag, _, _, cx| {
            cx.stop_propagation();
            cx.new(|_| drag.clone())
        })
        .on_drag_move(move |event: &DragMoveEvent<DragPlace>, window, cx| {
            if event.drag(cx).0 == id {
                let place = part_of(event.bounds, event.event.position);
                moves.update(cx, |chooser, cx| chooser.point_at(place, window, cx));
            }
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let held = event.keystroke.modifiers;
            if held.control || held.alt || held.platform {
                return;
            }
            let step = if held.shift { LARGE_STEP } else { STEP };
            let [right, up] = match event.keystroke.key.as_str() {
                "left" => [-step, 0.],
                "right" => [step, 0.],
                "up" => [0., step],
                "down" => [0., -step],
                _ => return,
            };
            cx.stop_propagation();
            keys.update(cx, |chooser, cx| {
                let [saturation, bright] = chooser.in_square(cx);
                chooser.point_at([saturation + right, bright + up], window, cx);
            });
        })
}

/// Returns saturation and brightness below the pointer.
fn part_of(square: Bounds<Pixels>, at: Point<Pixels>) -> [f32; 2] {
    if square.size.width <= Pixels::ZERO || square.size.height <= Pixels::ZERO {
        return [0., 0.];
    }
    [
        (at.x - square.left()) / square.size.width,
        1. - (at.y - square.top()) / square.size.height,
    ]
}
