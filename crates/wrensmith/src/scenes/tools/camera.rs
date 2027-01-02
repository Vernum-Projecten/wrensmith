// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The way of the camera to what is selected.

use gpui_kit::{Action, Entity, InteractiveElement, actions};

use crate::engine::Engine;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::scenes::view::KEY_CONTEXT;

actions!(
    scene,
    [
        /// Brings the camera so near to the selection that it fills the view.
        FocusOnSelection,
    ]
);

pub(super) fn add_items(menus: &mut Menus) {
    menus.shortcut("f", Box::new(FocusOnSelection), KEY_CONTEXT);
    let name = Text::new("tools.focus");
    menus.item(Place(MenuName::View, 70, 10), name, FocusOnSelection);
}

pub(super) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_this = action.partial_eq(&FocusOnSelection);
    is_this.then(|| Text::new("scene.no_scene"))
}

pub(super) fn handle<E: InteractiveElement>(element: E, engine: &Entity<Engine>) -> E {
    super::on(element, &FocusOnSelection, engine, |engine, cx| {
        engine.look_at_selection(cx);
    })
}
