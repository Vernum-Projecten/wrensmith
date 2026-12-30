// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Panels for the tests. The app has none of its own yet.

use std::collections::BTreeSet;

use gpui_kit::{
    App, Context, FocusHandle, Focusable, InteractiveElement, IntoElement, Keystroke,
    OperatingSystem, ParentElement, Render, Window, div,
};

use super::{PanelKind, Side, add, commands};
use crate::language::Text;
use crate::layouts;
use crate::menus::{Item, Menus, WINDOW_CONTEXT};

pub(crate) struct Plain {
    name: &'static str,
    focus: FocusHandle,
}

impl Focusable for Plain {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Plain {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().track_focus(&self.focus).child(self.name)
    }
}

/// Returns the panels of the designs. Their titles are words that the app has already.
pub(crate) fn kinds() -> Vec<PanelKind> {
    let kind = |name, title, side, order| {
        PanelKind::new(name, title, side, order, move |_, cx| Plain {
            name,
            focus: cx.focus_handle(),
        })
    };
    vec![
        kind("scene", Text::new("menu.add.title"), Side::Left, 10),
        kind("view", Text::new("menu.game.title"), Side::Middle, 10),
        kind("assets", Text::new("menu.file.title"), Side::Bottom, 10),
        kind("console", Text::new("menu.tools.title"), Side::Bottom, 20),
        kind("inspector", Text::new("menu.edit.title"), Side::Right, 10),
        kind("agent", Text::new("menu.task.title"), Side::Right, 20),
    ]
}

pub(crate) fn add_all(cx: &mut App) {
    for kind in kinds() {
        add(kind, cx);
    }
}

/// The app has these keys only when it has panels, so the tests of the menus do not see them.
#[test]
fn the_keys_for_panels_are_free_on_every_system() {
    for system in [
        OperatingSystem::Mac,
        OperatingSystem::Windows,
        OperatingSystem::Linux,
    ] {
        let mut menus = Menus::new(system);
        crate::add_items(&mut menus);
        commands::add_items(&mut menus);
        commands::add_panels(&mut menus, &kinds());
        layouts::add_items(&mut menus);
        let places: BTreeSet<_> = menus.items().iter().map(Item::place).collect();
        assert_eq!(places.len(), menus.items().len(), "{system:?}");
        let mut keys = BTreeSet::new();
        for shortcut in menus.shortcuts() {
            let stroke = Keystroke::parse_with_os(shortcut.keys(), system).unwrap();
            if shortcut.context() == WINDOW_CONTEXT {
                assert!(
                    keys.insert(stroke.unparse(system)),
                    "{stroke:?} on {system:?}"
                );
                let mut items = menus.items().iter().filter_map(Item::action);
                assert!(items.any(|action| action.partial_eq(shortcut.action())));
            }
        }
    }
}
