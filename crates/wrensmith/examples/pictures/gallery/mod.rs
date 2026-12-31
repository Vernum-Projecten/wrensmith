// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! One page with every component that the app uses, in every state. It shows what the theme
//! does. Only the pictures and the tests have it, and the app does not.

#![expect(
    clippy::disallowed_methods,
    reason = "it shows each component as it looks when it is off"
)]

mod content;
mod controls;
mod panels;
mod work;

use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::menu::{AppMenuBar, PopupMenu};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::select::SelectState;
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::table::TableState;
use gpui_kit::component::tree::{TreeItem, TreeState};
use gpui_kit::component::{
    ActiveTheme, IndexPath, StyledExt, Theme, TitleBar, WindowExt, h_flex, v_flex,
};
use gpui_kit::{
    App, AppContext, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, actions, div, rems,
};
use wrensmith::theme::{TextSizes, scaled, title_bar_height};

use content::Assets;

actions!(gallery, [Duplicate, Rename, Hidden, Delete]);

/// The states of the components, and the page that shows them.
pub(crate) struct Gallery {
    focus: FocusHandle,
    empty: Entity<InputState>,
    filled: Entity<InputState>,
    locked: Entity<InputState>,
    number: Entity<InputState>,
    long: Entity<TextareaState>,
    select: Entity<SelectState<Vec<&'static str>>>,
    slider: Entity<SliderState>,
    tree: Entity<TreeState>,
    table: Entity<TableState<Assets>>,
    menu: Entity<PopupMenu>,
    bar: Entity<AppMenuBar>,
    panels: panels::Panels,
    work: work::Work,
    /// Whether the small window below its button is open.
    pub(crate) popover: bool,
    _follows_size: Subscription,
}

impl Gallery {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |text: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Search assets")
                    .default_value(text)
            })
        };
        // A menu shows the keys of an item.
        if let Ok(keys) =
            KeyBinding::load("secondary-d", Box::new(Duplicate), None, false, None, cx)
        {
            cx.bind_keys([keys]);
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            empty: input("", window, cx),
            filled: input("Kestrel 41", window, cx),
            locked: input("Kestrel 41", window, cx),
            number: input("1.10", window, cx),
            long: cx.new(|cx| {
                TextareaState::new(window, cx).default_value("Find food before\nthe sun goes down")
            }),
            select: cx.new(|cx| {
                let choices = vec!["Fast", "Slow", "Forager"];
                SelectState::new(choices, Some(IndexPath::default()), window, cx)
            }),
            slider: cx.new(|_| SliderState::new().min(0.).max(100.).default_value(60.)),
            tree: cx.new(|cx| {
                let mut tree = TreeState::new(cx).items(vec![
                    TreeItem::new("island", "Island").expanded(true).children([
                        TreeItem::new("sun", "Sun"),
                        TreeItem::new("creatures", "Creatures")
                            .expanded(true)
                            .children([
                                TreeItem::new("kestrel", "Kestrel 41"),
                                TreeItem::new("forager", "Forager 4"),
                            ]),
                        TreeItem::new("rocks", "Rocks").disabled(true),
                    ]),
                ]);
                tree.set_selected_index(Some(3), cx);
                tree
            }),
            table: cx.new(|cx| {
                let mut table = TableState::new(Assets, window, cx);
                table.set_selected_row(1, cx);
                table
            }),
            menu: PopupMenu::build(window, cx, |menu, _, _| {
                menu.menu("Duplicate", Box::new(Duplicate))
                    .menu_with_disabled("Rename", Box::new(Rename), true)
                    .separator()
                    .menu_with_check("Hidden", true, Box::new(Hidden))
                    .menu("Delete", Box::new(Delete))
            }),
            bar: AppMenuBar::new(cx),
            panels: panels::Panels::new(window, cx),
            work: work::Work::new(window, cx),
            popover: true,
            // These keep widths in pixels, so they ask again when the size changes.
            _follows_size: cx.observe_global_in::<Theme>(window, |this, window, cx| {
                this.table.update(cx, TableState::refresh);
                this.panels.follow_size(window, cx);
            }),
            focus,
        }
    }
}

/// Opens a question over the page.
pub(crate) fn ask(window: &mut Window, cx: &mut App) {
    window.open_alert_dialog(cx, |dialog, _, cx| {
        let buttons = DialogButtonProps::default()
            .ok_text("Delete")
            .show_cancel(true);
        dialog
            .title("Delete “Kestrel 41”?")
            .description("The entity and its 3 children leave the scene. You can undo this.")
            .button_props(buttons)
            .width(scaled(448., cx))
    });
}

/// Shows a message in the corner of the window.
pub(crate) fn notify(window: &mut Window, cx: &mut App) {
    let note = Notification::error("Read what happened in the console.").title("The game stopped");
    window.push_notification(note.autohide(false), cx);
}

/// A card of the page with a title.
fn card(title: &'static str, cx: &App) -> Div {
    v_flex()
        .w(rems(27.))
        .max_w_full()
        .flex_shrink_0()
        .p_3()
        .gap_2()
        .bg(cx.theme().sidebar)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
        .child(div().font_semibold().child(title))
}

/// Things beside each other that wrap in a narrow window.
fn row() -> Div {
    h_flex().w_full().flex_wrap().gap_2()
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().tab_bar)
            .text_color(cx.theme().foreground)
            .text_normal()
            .child(
                TitleBar::new()
                    .h(title_bar_height(cx))
                    .bg(cx.theme().title_bar)
                    .child(self.bar.clone()),
            )
            .child(
                div()
                    .id("page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_start()
                            .gap_3()
                            .p_3()
                            .child(controls::buttons(cx))
                            .child(self.fields(cx))
                            .child(self.choices(cx))
                            .child(Self::tabs(cx))
                            .child(self.rows(cx))
                            .child(self.assets(cx))
                            .child(self.commands(cx))
                            .child(content::messages(cx))
                            .child(content::facts(cx))
                            .child(content::code(cx))
                            .child(content::languages(cx))
                            .child(self.work.code(cx))
                            .child(self.work.difference(cx))
                            .child(self.work.commands(cx))
                            .child(self.work.popups(self.popover, cx))
                            .child(self.panels.dock(cx))
                            .child(self.panels.list(cx))
                            .child(panels::toolbar(cx))
                            .child(panels::sidebar(cx))
                            .child(panels::settings(cx)),
                    ),
            )
            .child(content::status(cx))
    }
}

fn text(text: impl Into<SharedString>) -> Div {
    div().child(text.into())
}
