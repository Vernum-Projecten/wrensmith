// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window of a second start that the running app did not take over.
//!
//! Two apps on the same files could undo each other's work, so this process only says what to
//! do, and ends.

#[cfg(test)]
mod tests;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::label::Label;
use gpui_kit::component::{ActiveTheme, StyledExt, h_flex, v_flex};
use gpui_kit::{
    App, AppContext, Bounds, Context, FocusHandle, InteractiveElement, IntoElement,
    OperatingSystem, ParentElement, Render, ScrollHandle, Styled, Subscription, Task, Window,
    WindowBounds, WindowOptions, div, prelude::FluentBuilder, px, size,
};

use crate::language::Text;
use crate::menus::{Menus, SYSTEM};
use crate::messages::button;
use crate::process::AlreadyOpen;
use crate::theme::{self, TextSizes};
use crate::window::{self, CloseWindow, closes_window, reading};

const TITLE: Text = Text::new("already_open.title");
const CONTEXTS: &str = "Wrensmith AlreadyOpen";
const CONTEXT: &str = "AlreadyOpen";

pub(crate) fn add_items(menus: &mut Menus) {
    menus.shortcut("escape", Box::new(CloseWindow), CONTEXT);
}

/// Opens the window. Closing it ends this process, because it has no other window.
#[must_use = "the window opens later, and only the task knows whether it did"]
pub(crate) fn open(why: AlreadyOpen, cx: &mut App) -> Task<Result<(), crate::StartError>> {
    open_on(SYSTEM, why, cx)
}

fn open_on(
    system: OperatingSystem,
    why: AlreadyOpen,
    cx: &mut App,
) -> Task<Result<(), crate::StartError>> {
    let options = options(system, cx);
    let room = window::wanted_size(&options);
    let opening = gpui_kit::open_window(options, cx, move |window, cx| {
        window.on_next_frame(move |window, cx| {
            window::make_room(room, window, cx);
        });
        cx.new(|cx| AlreadyOpenWindow::new(system, why, window, cx))
    });
    cx.spawn(async move |_| match opening.await {
        Ok(_) => Ok(()),
        Err(error) => Err(crate::StartError(error.into())),
    })
}

#[expect(
    clippy::disallowed_methods,
    reason = "the system places and limits windows in pixels"
)]
fn options(system: OperatingSystem, cx: &App) -> WindowOptions {
    let windows = system == OperatingSystem::Windows;
    let options = if windows {
        window::options_with_title_bar(TITLE, cx)
    } else {
        window::options(TITLE, cx)
    };
    // The person can have chosen a large text for the app. The smallest window still has room
    // for the title bar, some lines and the button.
    let scaled = |width, height| size(theme::scaled(width, cx), theme::scaled(height, cx));
    let wanted = scaled(480., 230.);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, wanted, cx))),
        window_min_size: Some(window::smallest(
            system,
            size(px(360.), px(200.)).max(&scaled(360., 200.)),
        )),
        is_minimizable: windows,
        ..options
    }
}

struct AlreadyOpenWindow {
    system: OperatingSystem,
    why: AlreadyOpen,
    close: FocusHandle,
    scroll: ScrollHandle,
    _subscriptions: [Subscription; 2],
}

impl AlreadyOpenWindow {
    fn new(
        system: OperatingSystem,
        why: AlreadyOpen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let close = cx.focus_handle();
        close.focus(window, cx);
        Self {
            system,
            why,
            close,
            scroll: ScrollHandle::new(),
            _subscriptions: [
                theme::follow_system(window, cx),
                window::follow_language(TITLE, window, cx),
            ],
        }
    }
}

/// Returns what a person can do, with the program of each system that ends an app.
fn advice(why: AlreadyOpen, system: OperatingSystem) -> Text {
    match (why, system) {
        (AlreadyOpen::OtherVersion, _) => Text::new("already_open.other_version"),
        (AlreadyOpen::NoAnswer, OperatingSystem::Mac) => Text::new("already_open.no_answer_macos"),
        (AlreadyOpen::NoAnswer, OperatingSystem::Windows) => {
            Text::new("already_open.no_answer_windows")
        }
        (AlreadyOpen::NoAnswer, _) => Text::new("already_open.no_answer_linux"),
    }
}

impl Render for AlreadyOpenWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title_bar = window::draws_title_bar(self.system, window);
        let words = [
            Label::new(TITLE)
                .id("title")
                .w_full()
                .flex_shrink_0()
                .text_lg()
                .font_semibold(),
            Label::new(advice(self.why, self.system))
                .id("advice")
                .w_full()
                .flex_shrink_0(),
        ];
        let words = words.map(IntoElement::into_any_element);
        closes_window(v_flex())
            .key_context(CONTEXTS)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_normal()
            .when(title_bar, |this| {
                this.child(window::title_bar(cx).child(Label::new(TITLE).min_w_0().truncate()))
            })
            .child(
                reading::scrolls_with_keys(v_flex(), &self.scroll)
                    .flex_1()
                    .min_h_0()
                    .p_6()
                    .gap_3()
                    .child(reading::text("already-open", &self.scroll, words))
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_shrink_0()
                            .justify_flex_end()
                            .child(
                                button("close-window", Text::new("message.close"))
                                    .primary()
                                    .track_focus(&self.close)
                                    .on_click(|_, window, cx| {
                                        window.dispatch_action(Box::new(CloseWindow), cx);
                                    }),
                            ),
                    ),
            )
    }
}
