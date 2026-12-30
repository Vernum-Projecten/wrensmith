// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The command palette: every command of the app in one list that a person can search.
//!
//! It reads the same table as the menus, so a feature that adds its item is in both. A command
//! that has nothing to act on is in the list too, in grey, so that a person learns it exists.

mod search;
#[cfg(test)]
mod tests;

use std::cell::Cell;

use gpui_kit::base::LogicalStyledExt;
use gpui_kit::component::command::{Command, CommandItem, CommandState};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::label::Label;
use gpui_kit::component::live_region::LiveRegion;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, IndexPath, Sizable, WindowExt, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    Action, App, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Pixels, Render, SharedString, Styled, WeakEntity, Window, actions, div,
};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place, WINDOW_CONTEXT};
use crate::theme::{TextSizes, scaled};
use search::Words;

actions!(
    palette,
    [
        /// Opens the list of all commands.
        OpenPalette,
    ]
);

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item_with_keys(
        Place(MenuName::View, 10, 10),
        Text::new("menu.view.command_palette"),
        OpenPalette,
        "mod-shift-p",
    );
}

/// One command, as it was when the palette opened.
struct Entry {
    name: SharedString,
    place: SharedString,
    words: Words,
    action: Box<dyn Action>,
    keys: Option<Kbd>,
    is_checked: bool,
    /// Something in the window can run it now.
    is_available: bool,
}

/// Collects the commands for the part of the window that has the focus.
fn entries(before: &FocusHandle, window: &Window, cx: &App) -> Vec<Entry> {
    let menus = cx.global::<Menus>();
    let items = menus.items().iter().filter_map(|item| {
        let action = item.action()?;
        if action.partial_eq(&OpenPalette) {
            return None;
        }
        let (name, Place(menu, ..)) = (item.name(), item.place());
        let place = menu.text();
        Some(Entry {
            words: Words::new(&name, &place),
            name,
            place,
            keys: Kbd::binding_for_action(action, Some(WINDOW_CONTEXT), window),
            is_checked: item.state().checked,
            is_available: !item.state().disabled
                && window.is_action_available_in(action, before, cx),
            action: action.boxed_clone(),
        })
    });
    items.collect()
}

struct Palette {
    list: Entity<CommandState>,
    entries: Vec<Entry>,
    /// The entries that fit what was typed, in the order of the list.
    found: Vec<usize>,
    /// Had the focus before, so the command acts on it.
    before: FocusHandle,
}

impl Palette {
    fn search(&mut self, typed: &str, cx: &mut Context<Self>) {
        let found = search::find(self.entries.iter().map(|entry| &entry.words), typed);
        // What a person can run comes first.
        let (mut can, cannot): (Vec<_>, Vec<_>) = found.into_iter().partition(|index| {
            let entry = self.entries.get(*index);
            entry.is_some_and(|entry| entry.is_available)
        });
        can.extend(cannot);
        self.found = can;
        cx.notify();
    }

    fn run(&self, index: IndexPath, window: &mut Window, cx: &mut App) {
        let entry = self
            .found
            .get(index.row)
            .and_then(|at| self.entries.get(*at));
        let Some(entry) = entry else {
            return;
        };
        let (action, before) = (entry.action.boxed_clone(), self.before.clone());
        // It gives the focus back, and after that the command can move it on.
        window.close_dialog(cx);
        window.defer(cx, move |window, cx| {
            before.dispatch_action(action.as_ref(), window, cx);
        });
    }

    fn item(&self, index: usize) -> Option<CommandItem> {
        let entry = self.entries.get(index)?;
        let (name, place) = (entry.name.clone(), entry.place.clone());
        let (keys, is_checked) = (entry.keys.clone(), entry.is_checked);
        let is_available = entry.is_available;
        let item = CommandItem::new()
            .label(name.clone())
            .checked(is_checked)
            .disabled(!is_available)
            .child(move |_, cx| {
                h_flex()
                    .flex_row_dir(cx)
                    .w_full()
                    .gap_2()
                    .text_normal()
                    .child(
                        div()
                            .flex()
                            .flex_row_dir(cx)
                            .flex_wrap()
                            .flex_1()
                            .min_w_0()
                            .gap_x_2()
                            .child(name.clone())
                            .child(
                                div()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(place.clone()),
                            ),
                    )
                    .when(is_checked, |this| {
                        this.child(Icon::new(IconName::Check).small().flex_shrink_0())
                    })
                    .children(keys.clone().map(|keys| div().flex_shrink_0().child(keys)))
            });
        Some(item)
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items: Vec<_> = self.found.iter().filter_map(|at| self.item(*at)).collect();
        let (typed, confirmed) = (cx.weak_entity(), cx.weak_entity());
        Command::new(&self.list)
            .large()
            .bordered(false)
            .rounded(cx.theme().radius_lg)
            .filterable(false)
            .placeholder(Text::new("palette.placeholder"))
            .aria_label(Text::new("palette.placeholder"))
            .max_h(height(window, cx))
            .items(items)
            .on_query(move |query, _, cx| {
                update(&typed, cx, |this, cx| this.search(query, cx));
            })
            .on_confirm(move |index, window, cx| {
                update(&confirmed, cx, |this, cx| this.run(index, window, cx));
            })
            .empty(|_, _, cx| {
                v_flex()
                    .items_center()
                    .gap_1()
                    .p_6()
                    .text_normal()
                    .child(LiveRegion::new("nothing", Text::new("palette.nothing")))
                    .child(
                        Label::new(Text::new("palette.nothing_hint"))
                            .id("hint")
                            .text_center()
                            .text_color(cx.theme().muted_foreground),
                    )
            })
            .footer(|_, _, cx| {
                h_flex()
                    .flex_row_dir(cx)
                    .flex_wrap()
                    .gap_x_4()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_small()
                    .text_color(cx.theme().muted_foreground)
                    .child(SharedString::from(Text::new("palette.enter")))
                    .child(SharedString::from(Text::new("palette.escape")))
            })
    }
}

fn update(
    palette: &WeakEntity<Palette>,
    cx: &mut App,
    change: impl FnOnce(&mut Palette, &mut Context<Palette>),
) {
    // Fails when the palette closed, and then nobody waits for the answer.
    drop(palette.update(cx, change));
}

/// Leaves room for the field above the list and the line below it.
fn height(window: &Window, cx: &App) -> Pixels {
    let free = window.viewport_size().height - top(window, cx) - scaled(110., cx);
    free.min(scaled(440., cx)).max(scaled(40., cx))
}

fn top(window: &Window, cx: &App) -> Pixels {
    scaled(80., cx).min(window.viewport_size().height * 0.05)
}

/// Opens the palette over the window. `home` counts when nothing has the focus.
pub(crate) fn open(home: &FocusHandle, window: &mut Window, cx: &mut App) {
    let before = window.focused(cx).unwrap_or_else(|| home.clone());
    let list = cx.new(|cx| CommandState::new(window, cx));
    let palette = cx.new(|cx| {
        let mut palette = Palette {
            list: list.clone(),
            entries: entries(&before, window, cx),
            found: Vec::new(),
            before,
        };
        palette.search("", cx);
        palette
    });
    let is_new = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if is_new.replace(false) {
            list.focus_handle(cx).focus(window, cx);
        }
        let palette = palette.clone();
        dialog
            .close_button(false)
            .p_0()
            .width(scaled(720., cx))
            .margin_top(top(window, cx))
            .content(move |content, _, _| content.child(palette.clone()))
    });
}
