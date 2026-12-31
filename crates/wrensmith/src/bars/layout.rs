// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{DropdownMenu, PopupMenu};
use gpui_kit::component::{IconName, Sizable};
use gpui_kit::{
    Anchor, App, Context, Entity, IntoElement, Render, SharedString, Styled, Subscription, Window,
    rems,
};

use crate::language::Text;
use crate::layouts::{self, Delete, Reset, Save, Use};
use crate::panels::Side;
use crate::pieces::WithTip;
use crate::theme::scaled;
use crate::workspace::Workspace;

/// A narrower window has no room for the name of the layout.
const NARROW: f32 = 64.;

/// The button that shows the layout in use and offers the others.
pub(super) struct LayoutMenu {
    workspace: Entity<Workspace>,
    _changes: Subscription,
}

impl LayoutMenu {
    pub(super) fn new(workspace: Entity<Workspace>, cx: &mut Context<Self>) -> Self {
        Self {
            _changes: cx.observe(&workspace, |_, _, cx| cx.notify()),
            workspace,
        }
    }
}

impl Render for LayoutMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.workspace.read(cx).name().cloned();
        let name = name.unwrap_or_else(|| Text::new("layout.usual").into());
        let text = Text::new("bar.layout").with(&[("name", &name)]);
        let is_narrow = window.viewport_size().width < rems(NARROW).to_pixels(window.rem_size());
        let button = Button::new("layout")
            .ghost()
            .small()
            .accessibility_label(text.clone());
        let button = if is_narrow {
            button.icon(IconName::LayoutDashboard).with_tip(text)
        } else {
            button.label(text).dropdown_caret(true).max_w(rems(20.))
        };
        let workspace = self.workspace.clone();
        button
            .dropdown_menu(move |menu, window, cx| {
                // A question that opens from here gives the focus back to where it was before.
                let menu = match window.focused(cx) {
                    Some(before) => menu.action_context(before),
                    None => menu,
                };
                fill(menu, &workspace, cx)
            })
            .anchor(Anchor::TopRight)
    }
}

/// Offers the layouts, what can be done with them, the panels and the three sides.
fn fill(menu: PopupMenu, workspace: &Entity<Workspace>, cx: &App) -> PopupMenu {
    let now = workspace.read(cx).name().cloned();
    let usual = SharedString::from(Text::new("layout.usual"));
    let menu = menu // As high as there is room for. GPUI Kit scrolls it only when the window is lower.
        .max_h(scaled(900., cx))
        .label(Text::new("bar.layouts"))
        .menu_with_check(usual, now.is_none(), Box::new(Reset));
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
    let menu = match now {
        Some(_) => menu.menu(Text::new("menu.view.delete_layout"), Box::new(Delete)),
        None => menu,
    };
    let menu = menu.separator().label(Text::new("bar.panels"));
    // The menus of the app show the window in front, and this one shows its own window.
    let panels = workspace.read(cx).panels(cx).into_iter();
    let menu = panels.fold(menu, |menu, (toggle, name, is_seen)| {
        menu.menu_with_check(name, is_seen, Box::new(toggle))
    });
    let menu = menu.separator().label(Text::new("bar.sides"));
    let sides = [
        (Side::Left, Text::new("menu.view.left_side")),
        (Side::Right, Text::new("menu.view.right_side")),
        (Side::Bottom, Text::new("menu.view.bottom")),
    ];
    sides.into_iter().fold(menu, |menu, (side, name)| {
        let state = workspace.read(cx).side_state(side, cx);
        match side.toggle() {
            Some(action) if state.off.is_none() => {
                menu.menu_with_check(name, state.checked, action)
            }
            _ => menu,
        }
    })
}
