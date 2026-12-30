// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Editor settings": what a person chooses for the whole app. There is one of it.

mod general;
mod row;
#[cfg(test)]
mod tests;

use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::label::Label;
use gpui_kit::component::setting::{Settings, SettingsState};
use gpui_kit::component::{ActiveTheme, StyledExt, v_flex};
use gpui_kit::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, StyleRefinement, Styled, Subscription, Window,
    WindowBounds, WindowOptions, actions, div, prelude::FluentBuilder, px, size,
};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place, SYSTEM};
use crate::preferences::{self, Preferences};
use crate::theme::{self, Contrast, TextSizes, scaled};
use crate::window::single::{self, Single};
use crate::window::{CloseWindow, closes_window};
use crate::{messages, window};

actions!(
    wrensmith,
    [
        /// Shows the window with the editor settings.
        EditorSettings,
    ]
);

/// The key contexts of the window: the one of every window, and its own.
const CONTEXTS: &str = "Wrensmith SettingsWindow";
const CONTEXT: &str = "SettingsWindow";

const TITLE: Text = Text::new("editor_settings.title");

pub(crate) fn connect(cx: &mut App) {
    // A menu acts while the window in front is busy, and that can be this one.
    cx.on_action(|_: &EditorSettings, cx| cx.defer(open));
}

pub(crate) fn add_items(menus: &mut Menus) {
    let place = if menus.is_mac() {
        Place(MenuName::App, 20, 10)
    } else {
        Place(MenuName::Edit, 90, 10)
    };
    let name = Text::new("menu.app.settings");
    menus.item_with_keys(place, name, EditorSettings, "mod-,");
    menus.shortcut("escape", Box::new(CloseWindow), CONTEXT);
}

fn open(cx: &mut App) {
    let options = options(cx);
    let failed = Text::new("editor_settings.failed");
    single::open(Single::Settings, options, failed, SettingsWindow::new, cx);
}

#[expect(
    clippy::disallowed_methods,
    reason = "the system places and limits windows in pixels"
)]
fn options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(960.), px(680.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(640.), px(440.))),
        ..single::options(TITLE, SYSTEM, cx)
    }
}

struct SettingsWindow {
    /// The page in front, and the search.
    state: Entity<SettingsState>,
    focus: FocusHandle,
    _subscriptions: [Subscription; 6],
}

impl SettingsWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let state = cx.new(|cx| SettingsState::new(window, cx));
        state.focus_handle(cx).focus(window, cx);
        cx.defer(preferences::are_seen);
        Self {
            _subscriptions: [
                theme::follow_system(window, cx),
                preferences::look_again_with(window, cx),
                window::follow_language(TITLE, window, cx),
                // The button that puts a value back goes away with its own click.
                window::keep_focus(&focus, window, cx),
                messages::show_in(&focus, window, cx),
                cx.observe_global::<Preferences>(|_, cx| {
                    preferences::are_seen(cx);
                    cx.notify();
                }),
            ],
            state,
            focus,
        }
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title_bar = window::draws_title_bar(SYSTEM, window);
        // Large text in a small window leaves the most room to the settings.
        let most = window.viewport_size().width * 0.4;
        let list = scaled(220., cx).min(most);
        let heading = StyleRefinement::default()
            .text_xl()
            .font_semibold()
            .border_b_0()
            .pb_0();
        // The cards have the colour of the page in the themes with a strong contrast.
        let card = match theme::look(cx).contrast {
            Contrast::Normal => GroupBoxVariant::Fill,
            Contrast::Strong => GroupBoxVariant::Outline,
        };
        let settings = Settings::new("editor-settings")
            .state(&self.state)
            .sidebar_width(list)
            .sidebar_size_range(scaled(120., cx).min(list)..most.max(list))
            .page(general::page(card).header_style(&heading));
        closes_window(v_flex())
            .key_context(CONTEXTS)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().tab_bar)
            .text_color(cx.theme().foreground)
            .text_normal()
            .when(title_bar, |this| {
                let title = Label::new(TITLE).min_w_0().truncate();
                this.child(window::title_bar(cx).child(title))
            })
            .child(div().flex_1().min_h_0().child(settings))
    }
}
