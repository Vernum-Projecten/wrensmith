// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The field of a colour, with everything that opens below it: the code, the square, the sliders and ready colours.
//!
//! NOTE: gpui-component, `ColorSelect`: its popover has no largest height, and the colour that was below the pointer stays
//! in the code until the popover closes. So these are its parts in a popover of ours.

use gpui_kit::assets::IconName;
use gpui_kit::base::{ColorSwatch, LogicalStyledExt, NumberInput, TestSupportExt};
use gpui_kit::component::button::Button;
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    ActiveTheme, Colorize, Icon, Selectable, Sizable, ThemeStyled, h_flex, theme, v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, CursorStyle, DispatchPhase, Div, Entity, Focusable, Hsla, InteractiveElement,
    IntoElement, MouseDownEvent, ParentElement, Pixels, SharedString, StyleRefinement, Styled,
    Window, canvas, div, linear_color_stop, linear_gradient, rems,
};

use super::chooser::{Chooser, Kind, Way};
use super::colour::{colour_in, opaque};
use super::colour_square::square;
use super::light::Light;
use crate::language::Text;
use crate::pieces::{Flat, WithTip, colour_square, see_through_ground};
use crate::theme::{TextSizes, scaled};

/// The room around the colours that open, with the tabs and the code above them.
const AROUND: f32 = 8.;

/// The room for the ring around a part with the focus.
const FOCUS: f32 = 4.;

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

/// How many pieces the track with all hues has.
const HUES: u8 = 12;

pub(super) fn colour_field(
    chooser: &Entity<Chooser>,
    name: &SharedString,
    cx: &App,
) -> impl IntoElement + use<> {
    let state = chooser.read(cx);
    // Also one that somebody typed and that the scene has already.
    let chosen = colour_in(chooser, cx).ok().flatten();
    let chosen = chosen.or_else(|| Some(state.state.read(cx).value()?.into()));
    let code = chosen.map(Light::code);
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
                .children(chosen.map(|light| colour_square(light.colour, cx).size_3p5()))
                .child(div().flex_1().min_w_0().truncate().child(code))
                .child(Icon::new(IconName::ChevronDown).text_color(cx.theme().muted_foreground)),
        );
    let (turns, shows) = (chooser.clone(), chooser.clone());
    Popover::new("colours")
        .w_72()
        .trigger_style(StyleRefinement::default().w_full())
        .trigger(trigger)
        .track_focus(&state.code(cx).focus_handle(cx))
        .open(state.is_open(cx))
        .on_open_change(move |is_open, window, cx| {
            turns.update(cx, |chooser, cx| chooser.turns(*is_open, window, cx));
        })
        .content(move |_, window, cx| parts(&shows, window, cx))
}

fn parts(chooser: &Entity<Chooser>, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let state = chooser.read(cx).state.clone();
    state.update(cx, |state, cx| state.sync_pending_value(window, cx));
    let now = chooser.read(cx);
    let is_of_shape = now.is_of_shape;
    let colour = state.read(cx).displayed_color().unwrap_or_default();
    let room = scaled(FOCUS, cx);
    let way = match now.way {
        Way::Field => v_flex()
            .gap_2()
            .child(square(chooser, colour, window, cx))
            .child(tracks(chooser, colour, is_of_shape, cx))
            .child(numbers(chooser, is_of_shape, window, cx)),
        Way::Sliders => sliders(chooser, colour, !is_of_shape, cx),
        Way::Colours => ready(chooser, cx),
    };
    v_flex()
        .id("colour-parts")
        .test_support()
        .gap_2()
        .child(tabs(chooser, cx))
        .child(code(chooser, colour, cx))
        // What scrolls is cut at its edges, and the ring around a part with the focus stands outside of it.
        .child(
            div().mt(-room).ms(-room, cx).child(
                v_flex()
                    .id("colour-choices")
                    .max_h(height(window))
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .pt(room)
                            .ps(room, cx)
                            // Here the bar for scrolling has its place.
                            .pr_3()
                            .gap_3()
                            .child(div().id("way").test_support().child(way))
                            // A shape has a file with a plain colour.
                            .child(
                                v_flex()
                                    .children((!is_of_shape).then(|| glow(chooser, window, cx)))
                                    .child(says(now, cx)),
                            )
                            .children(row_of(
                                "here",
                                Text::new("inspector.colour_parts.here"),
                                &now.here,
                                chooser,
                                cx,
                            ))
                            .children(row_of(
                                "lately",
                                Text::new("inspector.colour_parts.lately"),
                                &now.lately,
                                chooser,
                                cx,
                            )),
                    ),
            ),
        )
}

/// The tabs and the code stay in sight also in the smallest window.
fn height(window: &Window) -> Pixels {
    let around = rems(AROUND).to_pixels(window.rem_size());
    (window.viewport_size().height - around).max(window.rem_size())
}

fn tabs(chooser: &Entity<Chooser>, cx: &App) -> impl IntoElement + use<> {
    let now = chooser.read(cx).way;
    let chooser = chooser.clone();
    TabBar::new("ways")
        .segmented()
        .small()
        .w_full()
        .selected_index(Way::ALL.iter().position(|way| *way == now).unwrap_or(0))
        .on_click(move |at, _, cx| {
            if let Some(way) = Way::ALL.get(*at) {
                chooser.update(cx, |chooser, cx| chooser.go(*way, cx));
            }
        })
        .children(Way::ALL.map(|way| {
            Tab::new().flex_1().label(match way {
                Way::Field => Text::new("inspector.colour_parts.field"),
                Way::Sliders => Text::new("inspector.colour_parts.sliders"),
                Way::Colours => Text::new("inspector.colour_parts.colours"),
            })
        }))
}

/// The code of the colour, with the one from before beside the new one.
fn code(chooser: &Entity<Chooser>, colour: Hsla, cx: &App) -> impl IntoElement + use<> {
    let now = chooser.read(cx);
    h_flex()
        .flex_row_dir(cx)
        .gap_2()
        .child(
            div().flex_1().min_w_0().child(
                Input::new(&now.code(cx))
                    .small()
                    .font_family(cx.theme().mono_font_family.clone())
                    .aria_label(Text::new("inspector.colour_parts.code")),
            ),
        )
        .child(
            h_flex()
                .flex_shrink_0()
                .child(colour_square(now.before.colour, cx).w_6().h_6())
                .child(colour_square(colour, cx).w_6().h_6()),
        )
        .child(
            Clipboard::new("copy")
                .small()
                .value(colour.to_hex())
                .tooltip(Text::new("inspector.colour_parts.copy"))
                .accessibility_label(Text::new("inspector.colour_parts.copy")),
        )
}

/// The hue and the opacity below the square, with the pipette.
fn tracks(
    chooser: &Entity<Chooser>,
    colour: Hsla,
    is_of_shape: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let now = chooser.read(cx);
    let (waits, has_view) = (now.takes_from_view, now.has_view(cx));
    let sliders = now.state.read(cx).sliders();
    let opacity = || {
        let name = Text::new("inspector.colour_parts.opacity");
        track(name, sliders.alpha(), [fades_in(colour, cx)], cx)
    };
    let words = Text::new("inspector.colour_parts.pipette");
    let tip = Text::new("inspector.colour_parts.pipette_tip");
    let turns = chooser.clone();
    let pipette = Button::new("pipette")
        .icon(IconName::Pipette)
        .flat(cx)
        .small()
        .selected(waits)
        .accessibility_label(words)
        .with_tip(tip)
        .described(tip)
        .off_because((!has_view).then(|| Text::new("inspector.colour_parts.no_view")))
        .on_click(move |_, _, cx| turns.update(cx, Chooser::turn_pipette));
    // What to do stands over the tracks, so nothing moves.
    let asks = waits.then(|| {
        LiveRegion::new("asks", Text::new("inspector.colour_parts.click"))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .text_small()
    });
    h_flex()
        .flex_row_dir(cx)
        .gap_2()
        .child(pipette)
        .child(
            div()
                .relative()
                .flex_1()
                .child(
                    v_flex()
                        .when(waits, Styled::invisible)
                        .child(track(
                            Text::new("inspector.colour_parts.hue"),
                            sliders.hue(),
                            hues(),
                            cx,
                        ))
                        .children((!is_of_shape).then(opacity)),
                )
                .children(asks),
        )
        .children(waits.then(|| takes_the_click(chooser)))
}

/// Takes the next click in the scene before anybody else has it. Every other click goes its usual way.
fn takes_the_click(chooser: &Entity<Chooser>) -> impl IntoElement + use<> {
    let chooser = chooser.clone();
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.set_window_cursor_style(CursorStyle::Crosshair);
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && chooser.read(cx).takes_from_view
                    && chooser.update(cx, |chooser, cx| {
                        chooser.take_from_view(event.position, window, cx)
                    })
                {
                    cx.stop_propagation();
                    window.prevent_default();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Red, green and blue, or the other numbers of a colour.
fn numbers(
    chooser: &Entity<Chooser>,
    is_of_shape: bool,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let now = chooser.read(cx);
    let (turns, other) = match now.kind {
        Kind::Rgb => ("RGB", Kind::Hsl),
        Kind::Hsl => ("HSL", Kind::Rgb),
    };
    let names = match now.kind {
        Kind::Rgb => [
            Text::new("inspector.red"),
            Text::new("inspector.green"),
            Text::new("inspector.blue"),
        ],
        Kind::Hsl => [
            Text::new("inspector.colour_parts.hue"),
            Text::new("inspector.colour_parts.saturation"),
            Text::new("inspector.colour_parts.lightness"),
        ],
    };
    let names = names
        .into_iter()
        .chain([Text::new("inspector.colour_parts.opacity")]);
    let letters = now.kind.letters().into_iter();
    let count = if is_of_shape { 3 } else { 4 };
    let fields = now.numbers.iter().zip(letters).zip(names).take(count);
    let fields = fields.map(|((input, letter), name)| {
        div()
            .flex_1()
            .min_w_0()
            .child(number(input, letter, name, window, cx))
    });
    let chooser = chooser.clone();
    h_flex()
        .flex_row_dir(cx)
        .gap_1()
        .child(
            Button::new("kind")
                .outline()
                .small()
                .px_1()
                .label(turns)
                .accessibility_label(
                    Text::new("inspector.colour_parts.kind").with(&[("kind", turns)]),
                )
                .with_tip(Text::new("inspector.colour_parts.other_kind"))
                .on_click(move |_, window, cx| {
                    chooser.update(cx, |chooser, cx| {
                        chooser.show_numbers_as(other, window, cx);
                    });
                }),
        )
        .children(fields)
}

fn number(
    input: &Entity<InputState>,
    letter: &'static str,
    name: Text,
    window: &Window,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let has_focus = input.focus_handle(cx).is_focused(window);
    let edge = if has_focus { theme.ring } else { theme.input };
    let letter = div()
        .ps(rems(0.25), cx)
        .font_family(theme.font_family.clone())
        .text_color(theme.muted_foreground)
        .child(letter);
    let text = Input::new(input)
        .small()
        .appearance(false)
        .h_full()
        .gap_0()
        .px_0()
        .rounded_none()
        .prefix(letter);
    div()
        .w_full()
        .h_6()
        .overflow_hidden()
        .rounded(theme.radius)
        .border_1()
        .border_color(edge)
        .bg_field(cx)
        .font_family(theme.mono_font_family.clone())
        .child(
            NumberInput::new(input)
                .stepper(false)
                .accessibility_label(name)
                .size_full()
                .input(text),
        )
        .when(has_focus, |field| field.focus_ring_style(window, cx))
}

/// Lets a colour be brighter than white. Its number keeps its place while it is off.
fn glow(chooser: &Entity<Chooser>, window: &Window, cx: &App) -> impl IntoElement + use<> {
    let now = chooser.read(cx);
    let name = Text::new("inspector.colour_parts.glow");
    let turns = chooser.clone();
    h_flex()
        .flex_row_dir(cx)
        .gap_2()
        .child(div().flex_1().min_w_0().child(SharedString::from(name)))
        .child(
            div()
                .w_16()
                .h_6()
                .when(!now.has_glow, Styled::invisible)
                .children(now.has_glow.then(|| {
                    let name = Text::new("inspector.colour_parts.times");
                    number(&now.glow, "x", name, window, cx)
                })),
        )
        .child(
            Switch::new("glow")
                .checked(now.has_glow)
                .accessibility_label(name)
                .on_change(move |is_on, _, cx| {
                    turns.update(cx, |chooser, cx| chooser.turn_glow(*is_on, cx));
                }),
        )
}

/// Says what is wrong with a number, or what the colour cannot be. Its room is always there, so nothing moves.
fn says(now: &Chooser, cx: &App) -> Div {
    let words = now.says(cx).map(|(words, is_wrong)| {
        let colour = if is_wrong {
            cx.theme().danger
        } else {
            cx.theme().muted_foreground
        };
        LiveRegion::new("says", words).w_full().text_color(colour)
    });
    div().min_h_5().text_small().children(words)
}

/// A row of colours that a click takes. Without any, it is not there.
fn row_of(
    id: &'static str,
    name: Text,
    colours: &[Hsla],
    chooser: &Entity<Chooser>,
    cx: &App,
) -> Option<AnyElement> {
    if colours.is_empty() {
        return None;
    }
    let now = chooser.read(cx).state.read(cx).value();
    let all = colours
        .iter()
        .map(|colour| swatch(*colour, now, chooser, cx));
    let row = v_flex()
        .id(id)
        .test_support()
        .gap_1()
        .child(
            div()
                .text_small()
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from(name)),
        )
        .child(h_flex().flex_row_dir(cx).gap_1().children(all));
    Some(row.into_any_element())
}

fn swatch(colour: Hsla, now: Option<Hsla>, chooser: &Entity<Chooser>, cx: &App) -> ColorSwatch {
    let colour = if chooser.read(cx).is_of_shape {
        opaque(colour)
    } else {
        colour
    };
    let chooser = chooser.clone();
    let is_now = now.is_some_and(|now| now.to_hex() == colour.to_hex());
    let edge = if is_now {
        cx.theme().foreground
    } else {
        cx.theme().input
    };
    ColorSwatch::new(SharedString::from(colour.to_hex()), colour)
        .selected(is_now)
        .size_5()
        .bg(colour)
        .border_1()
        .border_color(edge)
        .rounded(cx.theme().radius)
        .on_click(move |colour, _, window, cx| {
            chooser.update(cx, |chooser, cx| chooser.choose(colour, window, cx));
        })
}

fn sliders(chooser: &Entity<Chooser>, colour: Hsla, has_opacity: bool, cx: &App) -> Div {
    let sliders = chooser.read(cx).state.read(cx).sliders();
    let with = |saturation, lightness, opacity| Hsla {
        s: saturation,
        l: lightness,
        a: opacity,
        ..colour
    };
    let opacity = || {
        let name = Text::new("inspector.colour_parts.opacity");
        slider(
            name,
            sliders.alpha(),
            colour.a * 100.,
            [fades_in(colour, cx)],
            cx,
        )
    };
    v_flex()
        .gap_1()
        .child(slider(
            Text::new("inspector.colour_parts.hue"),
            sliders.hue(),
            colour.h * 360.,
            hues(),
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

/// All hues, from red to red again.
fn hues() -> impl Iterator<Item = Div> {
    (0..HUES).map(|at| {
        let hue = |at: u8| Hsla {
            h: f32::from(at) / f32::from(HUES),
            s: 1.,
            l: 0.5,
            a: 1.,
        };
        fades(hue(at), hue(at + 1))
    })
}

/// The ground with small squares shows what is see-through.
fn fades_in(colour: Hsla, cx: &App) -> Div {
    div()
        .relative()
        .flex_1()
        .h_full()
        .child(see_through_ground(cx).absolute().inset_0())
        .child(
            fades(colour.opacity(0.), opaque(colour))
                .absolute()
                .inset_0(),
        )
}

fn fades(from: Hsla, to: Hsla) -> Div {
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
    pieces: impl IntoIterator<Item = Div>,
    cx: &App,
) -> Div {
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
        .child(div().flex_1().child(track(name, state, pieces, cx)))
        .child(
            div()
                .w_8()
                .flex_shrink_0()
                .text_small()
                .text_right()
                .child(format!("{number:.0}")),
        )
}

/// A slider over its colours.
fn track(
    name: Text,
    state: &Entity<SliderState>,
    pieces: impl IntoIterator<Item = Div>,
    cx: &App,
) -> Div {
    h_flex()
        .relative()
        .h_6()
        .child(
            h_flex()
                .absolute()
                .left_0()
                .right_0()
                .h_2()
                .overflow_hidden()
                .rounded(cx.theme().radius)
                .children(pieces),
        )
        .child(
            Slider::new(state)
                .accessibility_label(name)
                .flex_1()
                .bg(cx.theme().transparent),
        )
}

fn ready(chooser: &Entity<Chooser>, cx: &App) -> Div {
    let now = chooser.read(cx).state.read(cx).value();
    let rows = READY.iter().enumerate().map(|(row, colour)| {
        let all = SHADES
            .iter()
            .map(|shade| swatch(colour(*shade), now, chooser, cx));
        h_flex().id(("ready", row)).gap_1().children(all)
    });
    v_flex().gap_1().children(rows)
}
