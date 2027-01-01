// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The window "Editor settings": what a person chooses for the whole app. There is one of it.

mod general;
mod key_field;
mod programs;
mod row;
mod shortcuts;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_of_keys;
#[cfg(test)]
mod tests_of_programs;
mod updates;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::group_box::GroupBoxVariant;
use gpui_kit::component::input::InputState;
use gpui_kit::component::setting::{Settings, SettingsState};
use gpui_kit::component::{ActiveTheme, StyledExt, v_flex};
use gpui_kit::{
    App, AppContext, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, StyleRefinement, Styled, Subscription, Window,
    WindowBounds, WindowOptions, actions, div, prelude::FluentBuilder, px, size,
};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place, SYSTEM};
use crate::preferences::{self, Name, Preferences};
use crate::theme::{self, Contrast, TextSizes, scaled};
use crate::window::places::{Remembered, Which};
use crate::window::single::{self, Single};
use crate::window::{CloseWindow, closes_window};
use crate::{messages, window};
use key_field::KeyField;
use programs::Programs;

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
    let failed = Text::new("editor_settings.failed");
    let options = options(cx);
    // Its pages scroll.
    let needs = options.window_min_size.unwrap_or_default();
    let build = SettingsWindow::new;
    single::open(Single::Settings, options, needs, failed, build, cx);
}

#[expect(
    clippy::disallowed_methods,
    reason = "the system places and limits windows in pixels"
)]
fn options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(960.), px(680.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(window::smallest(SYSTEM, size(px(640.), px(440.)))),
        ..single::options(TITLE, SYSTEM, cx)
    }
}

struct SettingsWindow {
    /// The page in front, and the search.
    state: Entity<SettingsState>,
    /// Finds a command by its keys.
    find: Entity<KeyField>,
    /// Finds a command by its name.
    names: Entity<InputState>,
    programs: Entity<Programs>,
    focus: FocusHandle,
    _place: Option<Entity<Remembered>>,
    _subscriptions: [Subscription; 11],
}

impl SettingsWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let state = cx.new(|cx| SettingsState::new(window, cx));
        state.focus_handle(cx).focus(window, cx);
        let find = cx.new(|cx| KeyField::new(Text::new("editor_settings.find_by_keys"), cx));
        let names = Text::new("editor_settings.find_by_name");
        let names = cx.new(|cx| InputState::new(window, cx).placeholder(names));
        let programs = cx.new(Programs::new);
        let updating = crate::updates::the(cx);
        let seen = cx.weak_entity();
        // The window is still being made.
        cx.defer(move |cx| drop(seen.update(cx, |this, cx| this.are_seen(cx))));
        Self {
            _subscriptions: [
                theme::follow_system(window, cx),
                preferences::look_again_with(window, cx),
                window::follow_language(TITLE, window, cx),
                // The button that puts a value back goes away with its own click.
                window::keep_focus(&focus, window, cx),
                messages::show_beside(&focus, window, cx),
                cx.observe_global::<Preferences>(|this, cx| {
                    this.are_seen(cx);
                    cx.notify();
                }),
                cx.observe(&state, |this, _, cx| {
                    this.are_seen(cx);
                    cx.notify();
                }),
                cx.observe(&find, |_, _, cx| cx.notify()),
                cx.observe(&names, |_, _, cx| cx.notify()),
                cx.observe(&programs, |_, _, cx| cx.notify()),
                cx.observe(&updating, |_, _, cx| cx.notify()),
            ],
            _place: Remembered::new(Which::Settings, window, cx),
            state,
            find,
            names,
            programs,
            focus,
        }
    }

    /// Takes away the message about problems that the page in front shows itself.
    fn are_seen(&self, cx: &mut Context<Self>) {
        let page = self.state.read(cx).selected_index().page_ix;
        if let Some(settings) = PAGES.get(page) {
            preferences::are_seen(settings, cx);
        }
    }
}

/// The settings of each page, in the order of the pages.
const PAGES: [&[Name]; 4] = [
    &[Name::Theme, Name::Contrast, Name::Size, Name::Language],
    &[Name::Shortcuts],
    &[Name::Git, Name::Cargo],
    &[Name::Updates],
];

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
        // A search can leave out the row above another one, and with it the need for a line.
        let search = self.state.read(cx).query(cx);
        let is_searching = !search.trim().is_empty();
        let general = general::page(card, is_searching);
        let shortcuts = shortcuts::page(&self.names, &self.find, &search, cx);
        let programs = programs::page(card, &self.programs);
        let updates = updates::page(card, is_searching);
        let settings = Settings::new("editor-settings")
            .state(&self.state)
            .sidebar_width(list)
            .sidebar_size_range(scaled(120., cx).min(list)..most.max(list))
            .page(general.header_style(&heading))
            .page(shortcuts.header_style(&heading))
            .page(programs.header_style(&heading))
            .page(updates.header_style(&heading));
        closes_window(v_flex())
            .key_context(CONTEXTS)
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().tab_bar)
            .text_color(cx.theme().foreground)
            .text_normal()
            .when(title_bar, |this| {
                this.child(single::title_bar(TITLE, false, cx))
            })
            .child(
                div()
                    .id("settings")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .child(settings),
            )
            .children(messages::beside(window, cx))
    }
}
