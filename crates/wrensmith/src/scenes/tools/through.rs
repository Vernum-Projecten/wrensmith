// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looking through the selected camera, and back.

use gpui_kit::{Action, Entity, InteractiveElement, actions};
use wrensmith_link::message::ThingNumber;

use super::on;
use crate::engine::Engine;
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::scenes::view::KEY_CONTEXT;

actions!(
    scene,
    [
        /// Shows a scene through the selected camera, which then goes along with the view.
        LookThroughCamera,
        /// Shows a scene from where the person looked before.
        BackToMyView,
    ]
);

pub(crate) const LOOK: Text = Text::new("through.look");
pub(crate) const BACK: Text = Text::new("through.back");

pub(super) fn add_items(menus: &mut Menus) {
    menus.item(Place(MenuName::View, 65, 10), LOOK, LookThroughCamera);
    menus.shortcut("escape", Box::new(BackToMyView), KEY_CONTEXT);
    menus.item(Place(MenuName::View, 65, 20), BACK, BackToMyView);
}

pub(super) fn why_not(action: &dyn Action) -> Option<Text> {
    if action.partial_eq(&LookThroughCamera) {
        Some(Text::new("through.why_no_camera"))
    } else {
        let is_back = action.partial_eq(&BackToMyView);
        is_back.then(|| Text::new("through.why_not_back"))
    }
}

/// Lets a window hear them: with one selected camera that the view does not look through yet, and while it looks
/// through one.
pub(super) fn handle<E: InteractiveElement>(
    element: E,
    selected: Option<ThingNumber>,
    now: Option<ThingNumber>,
    engine: &Entity<Engine>,
) -> E {
    let element = match selected.filter(|camera| now != Some(*camera)) {
        Some(camera) => on(element, &LookThroughCamera, engine, move |engine, cx| {
            engine.look_through(camera, cx);
        }),
        None => element,
    };
    if now.is_none() {
        return element;
    }
    on(element, &BackToMyView, engine, |engine, cx| {
        engine.look_from_my_view(cx);
    })
}
