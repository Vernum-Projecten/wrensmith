// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{App, Div, Hsla, ParentElement, Pixels, Styled, checkerboard, div};

use crate::theme::scaled;

/// The size of a square in the ground below a colour that is see-through.
const SQUARE: f32 = 4.;

/// The ground below what is see-through.
pub(crate) fn see_through_ground(cx: &App) -> Div {
    let squares = checkerboard(cx.theme().muted_foreground.opacity(0.5), SQUARE);
    div().bg(squares)
}

/// Shows a colour itself. The caller gives it a size.
pub(crate) fn colour_square(colour: Hsla, cx: &App) -> Div {
    // NOTE: gpui 0.3.0, `overflow_hidden` cuts to a rectangle and not to the round corners, so each layer has its own.
    let corner = (cx.theme().radius - scaled(1., cx)).max(Pixels::ZERO);
    let layer = || div().absolute().inset_0().rounded(corner);
    div()
        .relative()
        .flex_shrink_0()
        .border_1()
        .border_color(cx.theme().input)
        .rounded(cx.theme().radius)
        // What is see-through shows this ground.
        .when(colour.a < 1., |piece| {
            piece.child(see_through_ground(cx).absolute().inset_0().rounded(corner))
        })
        .child(layer().bg(colour))
}
