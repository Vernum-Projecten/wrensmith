// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The commands of the app as a whole: ending it, and hiding it on macOS.

use gpui_kit::{App, actions};

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::scenes::unsaved;

actions!(
    wrensmith,
    [
        /// Ends the app.
        Quit,
        /// Hides the windows of the app on macOS.
        Hide,
        /// Hides the windows of every other app on macOS.
        HideOthers,
        /// Shows the windows of every app on macOS again.
        ShowAll,
    ]
);

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| unsaved::quit(cx));
    if cfg!(target_os = "macos") {
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    }
}

pub(crate) fn add_items(menus: &mut Menus) {
    if menus.is_mac() {
        let place = |group, order| Place(MenuName::App, group, order);
        menus.services(place(30, 10));
        menus.item_with_keys(place(40, 10), Text::new("menu.app.hide"), Hide, "mod-h");
        menus.item_with_keys(
            place(40, 20),
            Text::new("menu.app.hide_others"),
            HideOthers,
            "alt-mod-h",
        );
        menus.item(place(40, 30), Text::new("menu.app.show_all"), ShowAll);
        menus.item_with_keys(place(50, 10), Text::new("menu.app.quit"), Quit, "mod-q");
    } else {
        let place = Place(MenuName::File, 90, 10);
        menus.item_with_keys(place, Text::new("menu.app.quit"), Quit, "mod-q");
    }
}
