// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The way down to the ground, for what is selected. The engine finds what is below each thing.

use gpui_kit::{Action, Entity, InteractiveElement, actions};
use wrensmith_link::message::ThingMove;

use super::{on, steps};
use crate::engine::Engine;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::scenes::view::KEY_CONTEXT;

actions!(
    scene,
    [
        /// Puts what is selected on what is below it.
        PutOnTheGround,
        /// The same without a key beside it in the menu of a Mac.
        PutOnTheGroundFromMenu,
    ]
);

pub(super) fn add_items(menus: &mut Menus) {
    menus.shortcut("end", Box::new(PutOnTheGround), KEY_CONTEXT);
    // A text needs this key.
    menus.item_without_keys(
        Place(MenuName::Edit, 48, 10),
        Text::new("tools.to_the_ground"),
        PutOnTheGround,
        PutOnTheGroundFromMenu,
    );
}

pub(super) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_this = action.partial_eq(&PutOnTheGround);
    is_this.then(|| Text::new("tools.why_not_to_the_ground"))
}

/// Lets a window hear it while something is selected.
pub(super) fn handle<E: InteractiveElement>(element: E, engine: &Entity<Engine>) -> E {
    let all: [&dyn Action; 2] = [&PutOnTheGround, &PutOnTheGroundFromMenu];
    all.into_iter().fold(element, |element, action| {
        on(element, action, engine, |engine, cx| {
            steps::take(engine, ThingMove::ToTheGround {}, cx);
        })
    })
}
