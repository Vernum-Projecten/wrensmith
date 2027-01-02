// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_kit::component::{IconName, Sizable};
use gpui_kit::{
    Action, Anchor, App, Context, Entity, IntoElement, ParentElement, Render, SharedString, Window,
    div,
};

use crate::editor_settings::{EditorSettings, KeyboardShortcuts};
use crate::language::Text;
use crate::layouts::{self, Delete, Reset, Save, Use};
use crate::menus::Menus;
use crate::pieces::{Flat, WithTip};
use crate::theme::{Dark, FollowSystem, Larger, Light, NormalSize, Smaller, StrongContrast};
use crate::updates::CheckForUpdates;
use crate::workspace::Workspace;

/// The button with the settings, and what a person changes often of them. The menus of the app have all of it too.
pub(super) struct Cog {
    workspace: Entity<Workspace>,
}

impl Cog {
    pub(super) const fn new(workspace: Entity<Workspace>) -> Self {
        Self { workspace }
    }
}

impl Render for Cog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = Text::new("bar.cog");
        let workspace = self.workspace.clone();
        let button = Button::new("cog")
            .flat(cx)
            .small()
            .icon(IconName::Settings)
            .accessibility_label(text)
            .with_tip(text)
            .dropdown_menu(move |menu, window, cx| {
                // A question that opens from here gives the focus back to where it was before.
                let menu = match window.focused(cx) {
                    Some(before) => menu.action_context(before),
                    None => menu,
                };
                fill(menu, &workspace, window, cx)
            })
            .anchor(Anchor::TopRight);
        div().child(button)
    }
}

fn fill(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let workspace = workspace.clone();
    menu.menu(Text::new("menu.app.settings"), Box::new(EditorSettings))
        .menu(
            Text::new("editor_settings.shortcuts"),
            Box::new(KeyboardShortcuts),
        )
        .separator()
        .submenu(Text::new("bar.theme"), window, cx, |menu, _, cx| {
            let menu = menu
                .item(item(Text::new("menu.view.follow_system"), FollowSystem, cx))
                .item(item(Text::new("menu.view.light"), Light, cx))
                .item(item(Text::new("menu.view.dark"), Dark, cx));
            menu.separator().item(item(
                Text::new("menu.view.strong_contrast"),
                StrongContrast,
                cx,
            ))
        })
        .submenu(Text::new("bar.text_size"), window, cx, |menu, _, cx| {
            menu.item(item(Text::new("menu.view.larger"), Larger, cx))
                .item(item(Text::new("menu.view.smaller"), Smaller, cx))
                .item(item(Text::new("menu.view.normal_size"), NormalSize, cx))
        })
        .submenu(Text::new("bar.layout"), window, cx, move |menu, _, cx| {
            layouts(menu, &workspace, cx)
        })
        .separator()
        .menu(Text::new("menu.app.updates"), Box::new(CheckForUpdates))
}

/// Returns an item as the menus of the app show it now.
pub(super) fn item(text: Text, action: impl Action, cx: &App) -> PopupMenuItem {
    let state = cx.try_global::<Menus>().and_then(|it| it.state(&action));
    let state = state.unwrap_or_default();
    PopupMenuItem::new(text)
        .checked(state.checked)
        .disabled(state.off.is_some())
        .action(Box::new(action))
}

/// Offers the layouts, and what can be done with them.
fn layouts(menu: PopupMenu, workspace: &Entity<Workspace>, cx: &App) -> PopupMenu {
    let now = workspace.read(cx).name().cloned();
    let usual = SharedString::from(Text::new("layout.usual"));
    let menu = menu.menu_with_check(usual, now.is_none(), Box::new(Reset));
    let names = layouts::names(cx).into_iter();
    let menu = names.fold(menu, |menu, name| {
        let is_used = now.as_ref() == Some(&name);
        menu.menu_with_check(name.clone(), is_used, Box::new(Use { name }))
    });
    let menu = menu
        .separator()
        .menu(Text::new("menu.view.save_layout"), Box::new(Save))
        .menu(Text::new("menu.view.reset_layout"), Box::new(Reset));
    // An item that cannot do anything now has no place here. The View menu has it, in grey.
    match now {
        Some(_) => menu.menu(Text::new("menu.view.delete_layout"), Box::new(Delete)),
        None => menu,
    }
}
