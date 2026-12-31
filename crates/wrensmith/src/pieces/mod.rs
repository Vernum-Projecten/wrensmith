// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Small parts that several screens share, made of the components of GPUI Kit.
//!
//! Each text in them wraps, so that long words and 200% text stay inside the window.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt, TestSupportExt};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, Sizable, StyledExt, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Div, ElementId, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, Styled, div, rems,
};

use crate::language::Text;
use crate::theme::TextSizes;

/// Is a button that can be off, and then says why.
pub(crate) trait OffBecause: Sized {
    /// Turns the button off when there is a reason. Its tip and a screen reader say the reason.
    fn off_because(self, reason: Option<impl Into<SharedString>>) -> Self;
}

impl OffBecause for Button {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the place that adds the reason"
    )]
    fn off_because(self, reason: Option<impl Into<SharedString>>) -> Self {
        match reason {
            Some(reason) => self.disabled(true).tooltip(reason),
            None => self,
        }
    }
}

/// Makes a button whose name continues on the next line when it is long.
pub(crate) fn button(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Button {
    let name = name.into();
    Button::new(id)
        .accessibility_label(name.clone())
        .h_auto()
        .min_h(rems(2.))
        .max_w_full()
        .py_1()
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .text_normal()
                .child(name),
        )
}

/// Puts a part at the side where a line begins, which is the right one from right to left.
pub(crate) fn at_start(part: impl IntoElement, cx: &App) -> Div {
    h_flex().flex_row_dir(cx).w_full().min_w_0().child(part)
}

/// Makes the same button with a picture before its name.
pub(crate) fn button_with_icon(
    id: impl Into<ElementId>,
    icon: IconName,
    name: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let name = name.into();
    Button::new(id)
        .accessibility_label(name.clone())
        .h_auto()
        .min_h(rems(2.))
        .max_w_full()
        .py_1()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .min_w_0()
                .gap_2()
                .child(Icon::new(icon).small().flex_shrink_0())
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_normal()
                        .child(name),
                ),
        )
}

/// Makes a button that opens a page outside the app, and says so to a screen reader.
pub(crate) fn link(id: impl Into<ElementId>, name: Text, page: &'static str, cx: &App) -> Button {
    // The Link of GPUI Kit 1.2.0 cannot be reached with the keyboard, and a button can.
    Button::new(id)
        .link()
        .compact()
        .role(Role::Link)
        .accessibility_label(name)
        .h_auto()
        .max_w_full()
        .child(
            h_flex()
                .flex_row_dir(cx)
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .min_w_0()
                        .whitespace_normal()
                        .text_normal()
                        .child(SharedString::from(name)),
                )
                .child(Icon::new(IconName::ExternalLink).xsmall().flex_shrink_0()),
        )
        .on_click(move |_, _, cx| cx.open_url(page))
}

/// Makes a box with an edge, for things that belong together.
pub(crate) fn card(cx: &App) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .bg(cx.theme().background)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
}

/// Makes a text that wraps, and that a screen reader finds.
pub(crate) fn text(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Label {
    Label::new(words).id(id).w_full().min_w_0().flex_shrink_0()
}

/// Makes the same text in the grey for what is beside the point.
pub(crate) fn muted(id: impl Into<ElementId>, words: impl Into<SharedString>, cx: &App) -> Label {
    text(id, words).text_color(cx.theme().muted_foreground)
}

/// Makes a heading.
pub(crate) fn heading(id: impl Into<ElementId>, words: impl Into<SharedString>) -> Label {
    text(id, words).font_semibold()
}

/// Shows a command for a terminal, with a button that copies it. The app never runs it.
pub(crate) fn command(
    id: &'static str,
    row: usize,
    command: impl Into<SharedString>,
    cx: &App,
) -> AnyElement {
    let command = command.into();
    h_flex()
        .id((id, row))
        .test_support()
        .flex_row_dir(cx)
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .items_start()
        .gap_2()
        .p_2()
        .bg_field(cx)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius)
        .child(
            div().flex_1().min_w_0().child(
                Label::new(command.clone())
                    .id("command")
                    .font_family(cx.theme().mono_font_family.clone())
                    .whitespace_normal(),
            ),
        )
        .child(
            Clipboard::new("copy")
                .small()
                .value(command)
                .tooltip(Text::new("copy.command"))
                .accessibility_label(Text::new("copy.command")),
        )
        .into_any_element()
}

/// Makes a mark at the start of a row, as wide as every other one.
pub(crate) fn mark(icon: IconName) -> Icon {
    Icon::new(icon).size(rems(1.25)).flex_shrink_0()
}
