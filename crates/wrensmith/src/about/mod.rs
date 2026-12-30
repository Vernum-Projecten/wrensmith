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
use gpui_kit::component::{ActiveTheme, Sizable, StyledExt, WindowExt, h_flex, v_flex};
use gpui_kit::{
    Action, AnyWindowHandle, App, AppContext, Axis, Bounds, Context, Entity, FocusHandle, Global,
    Image, InteractiveElement, IntoElement, OperatingSystem, ParentElement, Rems, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Window, WindowBounds, WindowId,
    WindowOptions, actions, div, img, prelude::FluentBuilder, px, rems, size,
};

use crate::app::{OpenGuide, OpenLicence, OpenSource, OpenWebsite, logo};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place, SYSTEM};
use crate::tasks;
use crate::theme::{self, TextSizes};
use crate::window::places::{self, Remembered, Which};
use crate::window::{CloseWindow, closes_window};
use crate::{APP_NAME, preferences, window};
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

const TITLE: Text = Text::new("about.title");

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
    menus.item(place, Text::new("menu.app.about"), About);
    menus.shortcut("escape", Box::new(CloseWindow), CONTEXT);
}

/// A window narrower than this puts each fact below its name.
const NARROW: Rems = Rems(26.);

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
    let options = places::restore(&Which::About, options(SYSTEM, cx), cx);
    let opening = gpui_kit::open_window(options, cx, |window, cx| {
        cx.set_global(Shown::Yes(window.window_handle()));
        cx.new(|cx| AboutWindow::new(window, cx))
    });
    let task = cx.spawn(async move |cx| {
        if opening.await.is_err() {
            cx.update(failed);
        }
    });
    tasks::keep(task, cx);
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
            window.push_notification(Notification::error(Text::new("about.failed")), cx);
        }));
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the system places and limits windows in pixels"
)]
fn options(system: OperatingSystem, cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(480.), px(440.)), cx);
    let windows = system == OperatingSystem::Windows;
    let options = if windows {
        window::options_with_title_bar(TITLE, cx)
    } else {
        window::options(TITLE, cx)
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(360.), px(320.))),
        // The title bar that we draw on Windows has a button for it, which has to work.
        is_minimizable: windows,
        ..options
    }
}

struct AboutWindow {
    facts: Facts,
    logo: Arc<Image>,
    focus: FocusHandle,
    _place: Option<Entity<Remembered>>,
    _subscriptions: [Subscription; 3],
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
            _place: Remembered::new(Which::About, window, cx),
            _subscriptions: [
                theme::follow_system(window, cx),
                preferences::look_again_with(window, cx),
                window::follow_language(TITLE, window, cx),
            ],
        }
    }
}

impl Render for AboutWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title_bar = window::draws_title_bar(SYSTEM, window);
        // Large text in a small window leaves no room for two things beside each other.
        let narrow = window.viewport_size().width < NARROW.to_pixels(window.rem_size());
        let layout = if narrow {
            Axis::Vertical
        } else {
            Axis::Horizontal
        };
        let list = DescriptionList::new()
            .columns(1)
            .bordered(false)
            .layout(layout)
            .label_width(rems(8.));
        let muted = cx.theme().description_list_label_foreground;
        let rows = self.facts.rows().into_iter().enumerate();
        let facts = rows.fold(list, |list, (row, (name, value))| {
            // Labels, because a screen reader does not read the plain text of a list.
            let name = Label::new(name).id(("name", row)).text_color(muted);
            let value = Label::new(value).id(("value", row));
            list.item(name.into_any_element(), value.into_any_element(), 1)
        });
        let copy = Clipboard::new("copy").small().value(self.facts.text());
        let copy_text = Text::new("about.copy");
        let copy = if narrow {
            // The text of this button is always one line, so it stands beside the button.
            h_flex()
                .flex_row_dir(cx)
                .gap_1()
                .child(copy.accessibility_label(copy_text))
                .child(Label::new(copy_text).flex_1().min_w_0())
        } else {
            h_flex().child(copy.label(copy_text))
        };
        closes_window(v_flex())
            .key_context(CONTEXTS)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .text_normal()
            .when(title_bar, |this| {
                // Beside the window buttons, large text can leave room for no letter at all.
                let title = (!narrow).then(|| Label::new(TITLE).min_w_0().truncate());
                this.child(window::title_bar(cx).children(title))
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
                        div()
                            .flex()
                            .map(|this| {
                                if narrow {
                                    this.flex_col()
                                } else {
                                    this.flex_row_dir(cx).items_center()
                                }
                            })
                            .flex_shrink_0()
                            .gap_4()
                            .child(
                                h_flex()
                                    .flex_row_dir(cx)
                                    .flex_shrink_0()
                                    .child(img(Arc::clone(&self.logo)).size_16()),
                            )
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .child(Label::new(APP_NAME).text_xl().font_semibold())
                                    .child(Label::new(Text::new("about.tagline"))),
                            ),
                    )
                    .child(div().flex_shrink_0().child(facts))
                    .child(
                        h_flex()
                            .flex_row_dir(cx)
                            .flex_shrink_0()
                            .flex_wrap()
                            .gap_3()
                            .child(link("website", Text::new("about.website"), OpenWebsite))
                            .child(link("guide", Text::new("about.guide"), OpenGuide))
                            .child(link("source", Text::new("about.source_code"), OpenSource))
                            .child(link("licence", Text::new("about.licence"), OpenLicence)),
                    )
                    .child(
                        // The button has no edge, so its icon stands under the text above it.
                        copy.flex_shrink_0().ms(rems(-0.5), cx),
                    ),
            )
    }
}

// The Link of GPUI Kit 1.2.0 cannot be reached with the keyboard, and a button can.
fn link(id: &'static str, text: Text, action: impl Action) -> Button {
    Button::new(id)
        .link()
        .compact()
        .role(Role::Link)
        .accessibility_label(text)
        // The label of a button is always one line, and this text continues on the next.
        .h_auto()
        .max_w_full()
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .child(SharedString::from(text)),
        )
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{OperatingSystem, TestAppContext};

    use super::options;

    #[gpui_kit::test]
    fn windows_leaves_the_title_bar_to_the_app(cx: &mut TestAppContext) {
        cx.update(crate::start);
        for (system, ours) in [
            (OperatingSystem::Windows, true),
            (OperatingSystem::Mac, false),
            (OperatingSystem::Linux, false),
        ] {
            let options = cx.update(|cx| options(system, cx));
            let bar = options.titlebar.unwrap();
            assert_eq!(bar.appears_transparent, ours, "{system:?}");
            assert_eq!(options.is_minimizable, ours, "{system:?}");
            assert!(bar.title.is_some(), "the taskbar shows the title");
        }
    }
}
