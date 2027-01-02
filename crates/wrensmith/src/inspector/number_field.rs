// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fields of numbers, alone and beside each other.
//!
//! NOTE: gpui-component 1.2.0, `NumberInput`: it always puts the number in the middle, so the number moves while
//! somebody types. So this is the one of gpui-base, with the same keys, around the usual field for text.

use gpui_kit::base::{LogicalStyledExt, NumberInput};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme, Sizable, ThemeStyled, h_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, Context, Focusable, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, relative, rems,
};

use super::content::{Field, Row};
use super::editing::Key;
use super::fields::Editor;
use super::live::with_drag;
use super::row_view::{NUMBER, with_escape};
use super::{Inspector, texts};
use crate::language::Text;
use crate::pieces::tip;
use crate::theme::TextSizes;

/// So many signs have room in one of several numbers, also in a narrower inspector. A tip shows all of a longer one.
const FITS: usize = 5;

/// What stands in a field beside its number.
#[derive(Default)]
pub(super) struct Beside<'a> {
    pub(super) letter: Option<String>,
    pub(super) unit: Option<&'a str>,
    /// Three numbers in a line need the room at the sides of a field.
    pub(super) is_narrow: bool,
    /// Whether the letter is there to drag the number.
    pub(super) can_drag: bool,
}

impl Inspector {
    /// Puts numbers beside each other, or below when there is no room.
    pub(super) fn numbers(
        &self,
        key: &Key,
        row: &Row,
        name: &SharedString,
        letters: impl Iterator<Item = String>,
        (window, cx): (&Window, &Context<Self>),
    ) -> AnyElement {
        // Three units beside each other take the room of the numbers.
        let unit = row.unit.as_deref();
        let unit = unit.filter(|_| matches!(row.field, Field::Range(_)));
        let is_four = matches!(row.field, Field::Turn(_)) && self.is_four(key);
        let fields = letters.enumerate().map(|(at, letter)| {
            let key = Key { at, ..key.clone() };
            let spoken = match letter.as_str() {
                "R" => Text::new("inspector.red").into(),
                "G" => Text::new("inspector.green").into(),
                "B" => Text::new("inspector.blue").into(),
                _ => SharedString::from(letter.clone()),
            };
            let name = SharedString::from(format!("{name} {spoken}"));
            let beside = Beside {
                letter: Some(letter),
                unit,
                is_narrow: !matches!(row.field, Field::Range(_)),
                // All four change together, and one alone goes nowhere.
                can_drag: !is_four,
            };
            div()
                .flex_1()
                .min_w(rems(NUMBER))
                // Two in each line.
                .when(is_four, |field| field.min_w(relative(0.4)))
                .child(self.number(&key, name, beside, window, cx))
        });
        h_flex()
            .flex_row_dir(cx)
            .flex_wrap()
            .w_full()
            .gap_1()
            .children(fields)
            .into_any_element()
    }

    pub(super) fn number(
        &self,
        key: &Key,
        name: SharedString,
        Beside {
            letter,
            unit,
            is_narrow,
            can_drag,
        }: Beside<'_>,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(Editor::Line { input, .. }) = self.editors.get(key) else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let colour = match letter.as_deref() {
            Some("X" | "R") => theme.red,
            Some("Y" | "G") => theme.green,
            Some("Z" | "B") => theme.blue,
            _ => theme.muted_foreground,
        };
        let has_letter = letter.is_some();
        let words = || div().font_family(theme.font_family.clone());
        let letter = letter.map(|letter| {
            let letter = words()
                .id("letter")
                .pe(rems(if is_narrow { 0.1875 } else { 0.375 }), cx)
                .text_color(colour)
                .child(letter);
            if can_drag {
                with_drag(key, letter, cx)
            } else {
                letter.into_any_element()
            }
        });
        let sign = unit.map(|unit| {
            let sign = texts::sign_of(unit).to_owned();
            words().text_color(theme.muted_foreground).child(sign)
        });
        let text = Input::new(input)
            .small()
            .appearance(false)
            .h_full()
            .gap_0()
            .rounded_none()
            .when_some(letter, Input::prefix)
            .when_some(sign, Input::suffix);
        let field = NumberInput::new(input)
            .stepper(false)
            .accessibility_label(name)
            .size_full()
            .input(text);
        let has_focus = input.focus_handle(cx).is_focused(window);
        let edge = if has_focus { theme.ring } else { theme.input };
        let (before, after) = sides(window.rem_size());
        let room = div()
            .h_full()
            .when(is_narrow, |room| room.ms(before, cx).me(after, cx));
        let field = div()
            .id(("number", key.at))
            .w_full()
            .h_6()
            .rounded(theme.radius)
            .border_1()
            .border_color(edge)
            .bg_field(cx)
            .font_family(theme.mono_font_family.clone())
            // Without this, a click at the edge goes to the number beside it.
            .child(div().size_full().overflow_hidden().child(room.child(field)))
            .when(has_focus, |field| field.focus_ring_style(window, cx));
        let whole = input.read(cx).value();
        let is_long = has_letter && whole.chars().count() > FITS;
        let field = field.when(is_long, |field| {
            field.tooltip(move |window, cx| tip(whole.clone()).build(window, cx))
        });
        with_escape(key, field, cx)
    }
}

/// Returns where the letter begins and the number ends in a narrow field, from its edges.
///
/// NOTE: gpui-component 1.2.0, `Input`, keeps 8 pixels free at each side. gpui-base 1.2.0, `TextElement`, moves the text
/// when the cursor comes within 10 pixels of the end. Those 10 lie behind the edge, so five signs stand still.
#[expect(
    clippy::disallowed_methods,
    reason = "that room has the same pixels at each size of the text"
)]
fn sides(root: Pixels) -> (Pixels, Pixels) {
    (root * 0.2 - px(8.), root * 0.05 - px(18.))
}
