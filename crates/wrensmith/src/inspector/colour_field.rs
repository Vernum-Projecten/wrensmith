// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The field of a colour, with the code, the sliders and the ready colours that open below it.
//!
//! NOTE: gpui-component 1.2.0, `ColorSelect`: its popover has no largest height, and it shows the colour below the
//! pointer in the code as if somebody had typed it. So these are its parts in a popover of ours.

use gpui_kit::assets::IconName;
use gpui_kit::base::{ColorSwatch, LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::color_picker::ColorPickerState;
use gpui_kit::component::input::Input;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::{ActiveTheme, Colorize, Icon, Sizable, h_flex, theme, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, Entity, Focusable, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, StyleRefinement, Styled, Window, checkerboard, div, linear_color_stop,
    linear_gradient, rems,
};

use super::colour::colour_in;
use crate::language::Text;
use crate::theme::TextSizes;

/// The room around the colours that open, and the line with the code above them.
const AROUND: f32 = 7.;

/// The ready colours, each from light to dark.
const READY: [fn(usize) -> Hsla; 9] = [
    theme::stone,
    theme::red,
    theme::orange,
    theme::yellow,
    theme::green,
    theme::cyan,
    theme::blue,
    theme::purple,
    theme::pink,
];
const SHADES: [usize; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];

/// The size of a square in the ground below a colour that is see-through.
const SQUARE: f32 = 4.;

/// How many pieces the track with all hues has.
const HUES: u8 = 12;

pub(super) fn colour_field(
    picker: &Entity<ColorPickerState>,
    name: &SharedString,
    has_opacity: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let state = picker.read(cx);
    // Also one that somebody typed and that the scene has already.
    let chosen = colour_in(picker, cx).ok().flatten().or(state.value());
    let code = chosen.map(|colour| colour.to_hex());
    let code = SharedString::from(code.unwrap_or_default());
    let trigger = Button::new("trigger")
        .outline()
        .small()
        .w_full()
        .accessibility_label(SharedString::from(format!("{name}, {code}")))
        .child(
            h_flex()
                .flex_row_dir(cx)
                .w_full()
                .gap_2()
                .children(chosen.map(|colour| piece(colour, cx).size_3p5()))
                .child(div().flex_1().min_w_0().truncate().child(code))
                .child(Icon::new(IconName::ChevronDown).text_color(cx.theme().muted_foreground)),
        );
    let (turns, shows) = (picker.clone(), picker.clone());
    let code = state.hex_input().focus_handle(cx);
    Popover::new("colours")
        .w_72()
        .trigger_style(StyleRefinement::default().w_full())
        .trigger(trigger)
        .track_focus(&code)
        .open(state.is_open())
        .on_open_change(move |is_open, _, cx| {
            turns.update(cx, |picker, cx| picker.set_open(*is_open, cx));
        })
        .content(move |_, window, cx| parts(&shows, has_opacity, window, cx))
}

/// Shows a colour itself.
pub(crate) fn piece(colour: Hsla, cx: &App) -> gpui_kit::Div {
    div()
        .flex_shrink_0()
        .border_1()
        .border_color(cx.theme().input)
        .rounded(cx.theme().radius)
        .overflow_hidden()
        // What is see-through shows this ground.
        .when(colour.a < 1., |piece| {
            piece
                .bg(cx.theme().background)
                .child(div().size_full().bg(checkerboard(
                    cx.theme().muted_foreground.opacity(0.5),
                    SQUARE,
                )))
        })
        .relative()
        .child(div().absolute().inset_0().bg(colour))
}

fn parts(
    picker: &Entity<ColorPickerState>,
    has_opacity: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    picker.update(cx, |picker, cx| picker.sync_pending_value(window, cx));
    let state = picker.read(cx);
    let colour = state.displayed_color().unwrap_or_default();
    v_flex()
        .id("colour-parts")
        .test_support()
        .gap_3()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .gap_2()
                .child(piece(colour, cx).size_5())
                .child(
                    Input::new(state.hex_input())
                        .small()
                        .aria_label(Text::new("inspector.colour_parts.code")),
                ),
        )
        .child(
            v_flex()
                .id("colour-choices")
                .max_h(height(window))
                .overflow_y_scrollbar()
                .child(
                    v_flex()
                        // Here the bar for scrolling has its place.
                        .pr_3()
                        .gap_3()
                        .child(sliders(picker, colour, has_opacity, cx))
                        .child(ready(picker, cx)),
                ),
        )
}

/// The code stays in sight also in the smallest window.
fn height(window: &Window) -> Pixels {
    let around = rems(AROUND).to_pixels(window.rem_size());
    (window.viewport_size().height - around).max(window.rem_size())
}

fn sliders(
    picker: &Entity<ColorPickerState>,
    colour: Hsla,
    has_opacity: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let sliders = picker.read(cx).sliders();
    let with = |saturation, lightness, opacity| Hsla {
        s: saturation,
        l: lightness,
        a: opacity,
        ..colour
    };
    let hues = (0..HUES).map(|at| {
        let hue = |at: u8| Hsla {
            h: f32::from(at) / f32::from(HUES),
            ..with(1., 0.5, 1.)
        };
        fades(hue(at), hue(at + 1))
    });
    let opacity = || {
        let track = fades(with(colour.s, colour.l, 0.), with(colour.s, colour.l, 1.));
        let name = Text::new("inspector.colour_parts.opacity");
        slider(name, sliders.alpha(), colour.a * 100., [track], cx)
    };
    v_flex()
        .gap_1()
        .child(slider(
            Text::new("inspector.colour_parts.hue"),
            sliders.hue(),
            colour.h * 360.,
            hues,
            cx,
        ))
        .child(slider(
            Text::new("inspector.colour_parts.saturation"),
            sliders.saturation(),
            colour.s * 100.,
            [fades(with(0., colour.l, 1.), with(1., colour.l, 1.))],
            cx,
        ))
        .child(slider(
            Text::new("inspector.colour_parts.lightness"),
            sliders.lightness(),
            colour.l * 100.,
            [
                fades(with(colour.s, 0., 1.), with(colour.s, 0.5, 1.)),
                fades(with(colour.s, 0.5, 1.), with(colour.s, 1., 1.)),
            ],
            cx,
        ))
        .children(has_opacity.then(opacity))
}

fn fades(from: Hsla, to: Hsla) -> gpui_kit::Div {
    div().flex_1().h_full().bg(linear_gradient(
        90.,
        linear_color_stop(from, 0.),
        linear_color_stop(to, 1.),
    ))
}

fn slider(
    name: Text,
    state: &Entity<SliderState>,
    number: f32,
    track: impl IntoIterator<Item = gpui_kit::Div>,
    cx: &App,
) -> gpui_kit::Div {
    h_flex()
        .gap_2()
        .child(
            div()
                .w_20()
                .flex_shrink_0()
                .text_small()
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from(name)),
        )
        .child(
            h_flex()
                .relative()
                .flex_1()
                .h_6()
                .child(
                    h_flex()
                        .absolute()
                        .left_0()
                        .right_0()
                        .h_2()
                        .overflow_hidden()
                        .rounded(cx.theme().radius)
                        .children(track),
                )
                .child(
                    Slider::new(state)
                        .accessibility_label(name)
                        .flex_1()
                        .bg(cx.theme().transparent),
                ),
        )
        .child(
            div()
                .w_8()
                .flex_shrink_0()
                .text_small()
                .text_right()
                .child(format!("{number:.0}")),
        )
}

fn ready(picker: &Entity<ColorPickerState>, cx: &App) -> impl IntoElement + use<> {
    let now = picker.read(cx).value();
    let rows = READY.iter().enumerate().map(|(row, colour)| {
        let all = SHADES.iter().map(|shade| {
            let colour = colour(*shade);
            let picker = picker.clone();
            ColorSwatch::new(SharedString::from(colour.to_hex()), colour)
                .selected(now == Some(colour))
                .size_5()
                .bg(colour)
                .border_1()
                .border_color(cx.theme().input)
                .on_click(move |colour, _, window, cx| {
                    picker.update(cx, |picker, cx| picker.select_color(colour, window, cx));
                })
        });
        h_flex().id(("ready", row)).gap_1().children(all)
    });
    v_flex().gap_1().children(rows)
}
