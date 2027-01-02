// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The ways between the folders. The back and forward buttons of a mouse do the same.

use gpui_kit::{Action, actions};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};

/// The key context of the panel.
pub(super) const KEY_CONTEXT: &str = "Assets";
/// Where its keys count. In the search field they belong to the text.
const KEYS: &str = "Assets && !Input";

/// The group of these ways in the command palette.
const GROUP: u16 = 45;

actions!(
    assets,
    [
        /// Shows the folder that was shown before.
        GoBack,
        /// Shows the folder from which the person went back.
        GoForward,
        /// Shows the folder around this one.
        GoUp,
    ]
);

pub(crate) fn add_items(menus: &mut Menus) {
    // The keys of the file manager of each system.
    let keys = if menus.is_mac() {
        ["cmd-[", "cmd-]", "cmd-up"]
    } else {
        ["alt-left", "alt-right", "alt-up"]
    };
    for (order, ((name, action), keys)) in (10..).step_by(10).zip(all().into_iter().zip(keys)) {
        menus.shortcut(keys, action.boxed_clone(), KEYS);
        menus.boxed_command(Place(MenuName::View, GROUP, order), name, action);
    }
}

fn all() -> [(Text, Box<dyn Action>); 3] {
    [
        (Text::new("assets.back"), Box::new(GoBack)),
        (Text::new("assets.forward"), Box::new(GoForward)),
        (Text::new("assets.up"), Box::new(GoUp)),
    ]
}

/// Says why one of the commands can do nothing now.
pub(crate) fn why_not(action: &dyn Action) -> Option<Text> {
    let is_ours = all().iter().any(|(_, own)| own.partial_eq(action));
    is_ours.then(|| Text::new("assets.why_not"))
}
