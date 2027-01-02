// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Puts the selected camera or light to where the view looks from. The engine finds the place.

use gpui_kit::{Action, Entity, InteractiveElement, actions};
use wrensmith_link::message::ThingMove;

use super::{on, steps};
use crate::engine::{Aim, Engine};
use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};

actions!(
    scene,
    [
        /// Lets the selected camera see what the view shows.
        PutCameraWhereILook,
        /// Lets the selected light shine from there.
        PutLightWhereILook,
    ]
);

/// Returns the item of a menu for a camera or a light.
pub(crate) fn item(aim: Aim) -> (Text, Box<dyn Action>) {
    match aim {
        Aim::Camera => (
            Text::new("tools.camera_here"),
            Box::new(PutCameraWhereILook),
        ),
        Aim::Light => (Text::new("tools.light_here"), Box::new(PutLightWhereILook)),
    }
}

pub(super) fn add_items(menus: &mut Menus) {
    for (order, aim) in [(20, Aim::Camera), (30, Aim::Light)] {
        let (name, action) = item(aim);
        menus.boxed_item(Place(MenuName::Edit, 48, order), name, action);
    }
}

pub(super) fn is_one(action: &dyn Action) -> bool {
    action.partial_eq(&PutCameraWhereILook) || action.partial_eq(&PutLightWhereILook)
}

pub(super) fn why_not(action: &dyn Action) -> Option<Text> {
    if action.partial_eq(&PutCameraWhereILook) {
        Some(Text::new("tools.why_no_camera_here"))
    } else {
        let is_light = action.partial_eq(&PutLightWhereILook);
        is_light.then(|| Text::new("tools.why_no_light_here"))
    }
}

/// Lets a window hear it while a camera or a light is the one selected thing.
pub(super) fn handle<E: InteractiveElement>(
    element: E,
    aim: Option<Aim>,
    engine: &Entity<Engine>,
) -> E {
    let Some(aim) = aim else {
        return element;
    };
    let (_, action) = item(aim);
    on(element, action.as_ref(), engine, |engine, cx| {
        steps::take(engine, ThingMove::ToTheView {}, cx);
    })
}
