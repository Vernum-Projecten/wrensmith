// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The About window: what this app is, and the facts a report of a problem needs.

mod facts;

use std::sync::Arc;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::description_list::DescriptionList;
use gpui_kit::component::label::Label;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, TitleBar, WindowExt, h_flex, v_flex};
use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext, Bounds, Context, Decorations, FocusHandle, Global,
    Image, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, WindowBounds, WindowId,
    WindowOptions, actions, div, img, prelude::FluentBuilder, px, rems, size,
};

use crate::help::{OpenGuide, OpenLicence, OpenSource, OpenWebsite};
use crate::menus::{MenuName, Menus, Place};
use crate::window::{CloseWindow, closes_window};
use crate::{logo, texts, window};
use facts::Facts;

actions!(
    wrensmith,
    [
        /// Shows the About window.
        About,
    ]
);

/// The key contexts of the window: the one of every window, and its own.
const CONTEXTS: &str = "Wrensmith AboutWindow";
const CONTEXT: &str = "AboutWindow";

pub(crate) fn connect(cx: &mut App) {
    // A menu acts while the window in front is busy, and that can be About itself.
    cx.on_action(|_: &About, cx| cx.defer(open));
}

pub(crate) fn add_items(menus: &mut Menus) {
    let place = if menus.is_mac() {
        Place(MenuName::App, 10, 10)
    } else {
        Place(MenuName::Help, 90, 10)
    };
    menus.item(place, texts::ABOUT, About);
    menus.shortcut("escape", Box::new(CloseWindow), CONTEXT);
}

/// Whether the About window is there. There is at most one.
#[derive(Default)]
enum Shown {
    #[default]
    No,
    Opening,
    Yes(AnyWindowHandle),
}

impl Global for Shown {}

/// Opens the About window, or brings the open one to the front.
fn open(cx: &mut App) {
    match cx.default_global::<Shown>() {
        Shown::Opening => return,
        Shown::Yes(handle) => {
            let handle = *handle;
            let front = handle.update(cx, |_, window, _| window.activate_window());
            if front.is_ok() {
                return;
            }
        }
        Shown::No => {}
    }
    cx.set_global(Shown::Opening);
    let options = options(cx);
    let opening = gpui_kit::open_window(options, cx, |window, cx| {
        cx.set_global(Shown::Yes(window.window_handle()));
        cx.new(|cx| AboutWindow::new(window, cx))
    });
    cx.spawn(async move |cx| {
        if opening.await.is_err() {
            cx.update(failed);
        }
    })
    .detach();
}

/// Returns the id of the About window while it is open.
pub(crate) fn window_id(cx: &App) -> Option<WindowId> {
    match cx.try_global::<Shown>()? {
        Shown::Yes(handle) => Some(handle.window_id()),
        Shown::No | Shown::Opening => None,
    }
}

fn failed(cx: &mut App) {
    cx.set_global(Shown::No);
    let place = cx
        .active_window()
        .or_else(|| cx.windows().into_iter().next());
    if let Some(place) = place {
        // NOTE: no specification governs this: our own design. A window that has just
        // closed has nobody left to tell.
        drop(place.update(cx, |_, window, cx| {
            window.push_notification(Notification::error(texts::ABOUT_FAILED), cx);
        }));
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the system places and limits windows in pixels"
)]
fn options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(480.), px(440.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(360.), px(320.))),
        is_minimizable: false,
        ..window::options(texts::ABOUT, cx)
    }
}

struct AboutWindow {
    facts: Facts,
    logo: Arc<Image>,
    focus: FocusHandle,
    _appearance: Subscription,
}

impl AboutWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Wayland knows the graphics card only after the first frame.
        cx.on_next_frame(window, |this, window, cx| {
            let card = facts::graphics_card(window);
            if card != this.facts.graphics_card {
                this.facts.graphics_card = card;
                cx.notify();
            }
        });
        Self {
            facts: Facts::read(window, cx),
            logo: logo::large(),
            focus,
            _appearance: window::follow_appearance(window, cx),
        }
    }
}

impl Render for AboutWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let client = matches!(window.window_decorations(), Decorations::Client { .. });
        let list = DescriptionList::new()
            .columns(1)
            .bordered(false)
            .label_width(rems(8.));
        let facts = self
            .facts
            .rows()
            .into_iter()
            .fold(list, |list, (name, value)| list.item(name, value, 1));
        closes_window(v_flex())
            .key_context(CONTEXTS)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .when(client, |this| {
                this.child(TitleBar::new().child(Label::new(texts::ABOUT)))
            })
            .child(
                v_flex()
                    .id("about")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_6()
                    .gap_4()
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_shrink_0()
                            .gap_4()
                            .child(img(Arc::clone(&self.logo)).size_16().flex_shrink_0())
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .child(Label::new(texts::APP_NAME).text_xl().font_semibold())
                                    .child(Label::new(texts::ABOUT_TAGLINE)),
                            ),
                    )
                    // The list draws its names small, so the values are small too and stand on one line.
                    .child(div().flex_shrink_0().text_sm().child(facts))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_shrink_0()
                            .flex_wrap()
                            .gap_3()
                            .child(link("website", texts::WEBSITE, OpenWebsite))
                            .child(link("guide", texts::GUIDE, OpenGuide))
                            .child(link("source", texts::SOURCE_CODE, OpenSource))
                            .child(link("licence", texts::LICENCE, OpenLicence)),
                    )
                    .child(
                        // The button has no edge, so its icon stands under the text above it.
                        h_flex().flex_shrink_0().ms(rems(-0.5), cx).child(
                            Clipboard::new("copy")
                                .small()
                                .label(texts::COPY_FACTS)
                                .value(self.facts.text()),
                        ),
                    ),
            )
    }
}

// The Link of GPUI Kit 1.2.0 cannot be reached with the keyboard, and a button can.
fn link(id: &'static str, text: &'static str, action: impl Action) -> Button {
    Button::new(id)
        .link()
        .compact()
        .role(Role::Link)
        .label(text)
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}
