// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the middle of the window shows when there is no panel in it.

use gpui_kit::component::button::Button;
use gpui_kit::component::empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, h_flex, v_flex};
use gpui_kit::{
    Action, App, AppContext, Context, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, rems,
};

use crate::app::OpenGuide;
use crate::language::Text;
use crate::layouts::Reset;
use crate::menus::WINDOW_CONTEXT;
use crate::palette::OpenPalette;
use crate::panels::Content;
use crate::theme::TextSizes;

/// Why there is nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Reason {
    // TODO(#88): show the start screen with the projects of the person.
    NoProject,
    /// The person hid or moved every panel of the middle.
    NoPanel,
}

/// Says why the middle is empty, and what the person can do now.
pub(crate) struct Start {
    reason: Reason,
    focus: FocusHandle,
}

impl Start {
    pub(crate) fn build(reason: Reason, cx: &mut App) -> Content {
        let view = cx.new(|cx| Self {
            reason,
            focus: cx.focus_handle(),
        });
        Content {
            focus: view.focus_handle(cx),
            view: view.into(),
        }
    }
}

impl Focusable for Start {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Start {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, text) = match self.reason {
            Reason::NoProject => (
                Text::new("start.no_project.title"),
                Text::new("start.no_project.text"),
            ),
            Reason::NoPanel => (
                Text::new("start.no_panel.title"),
                Text::new("start.no_panel.text"),
            ),
        };
        let find = button("find", Text::new("start.find"), OpenPalette, window);
        let other = match self.reason {
            Reason::NoProject => button("guide", Text::new("start.guide"), OpenGuide, window),
            Reason::NoPanel => button("reset", Text::new("start.reset"), Reset, window),
        };
        // Large text can be higher than the smallest window.
        v_flex()
            .id("start")
            .size_full()
            .overflow_y_scroll()
            .track_focus(&self.focus)
            .border_1()
            .border_color(cx.theme().transparent)
            .focus_visible(|style| style.border_color(cx.theme().ring))
            .bg(cx.theme().tab_bar)
            .text_normal()
            .child(
                Empty::new()
                    .flex_shrink_0()
                    .header(
                        EmptyHeader::new()
                            .title(EmptyTitle::new().child(Label::new(title).id("title")))
                            .description(
                                EmptyDescription::new().child(
                                    Label::new(text)
                                        .id("text")
                                        .text_color(cx.theme().muted_foreground),
                                ),
                            ),
                    )
                    .content(
                        EmptyContent::new()
                            .flex_row()
                            .flex_wrap()
                            .justify_center()
                            .gap_2()
                            .max_w(rems(40.))
                            .child(find)
                            .child(other),
                    ),
            )
    }
}

fn button(id: &'static str, name: Text, action: impl Action, window: &Window) -> Button {
    let keys = Kbd::binding_for_action(&action, Some(WINDOW_CONTEXT), window);
    Button::new(id)
        .accessibility_label(name)
        .child(
            h_flex()
                .gap_2()
                .child(gpui_kit::SharedString::from(name))
                .children(keys),
        )
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}
