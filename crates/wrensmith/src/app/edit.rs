// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edit commands that act on what has the focus. The focused part handles them.

use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};

use crate::language::Text;
use crate::menus::{Edit, MenuName, Menus, Place, WINDOW_CONTEXT};

pub(crate) fn add_items(menus: &mut Menus) {
    let place = |group, order| Place(MenuName::Edit, group, order);
    menus.edit(
        place(10, 10),
        Text::new("menu.edit.undo"),
        Undo,
        Edit::Undo,
        "mod-z",
    );
    menus.edit(
        place(10, 20),
        Text::new("menu.edit.redo"),
        Redo,
        Edit::Redo,
        "mod-shift-z",
    );
    if !menus.is_mac() {
        // A text has both too.
        menus.shortcut("ctrl-y", Box::new(Redo), WINDOW_CONTEXT);
    }
    menus.edit(
        place(20, 10),
        Text::new("menu.edit.cut"),
        Cut,
        Edit::Cut,
        "mod-x",
    );
    menus.edit(
        place(20, 20),
        Text::new("menu.edit.copy"),
        Copy,
        Edit::Copy,
        "mod-c",
    );
    menus.edit(
        place(20, 30),
        Text::new("menu.edit.paste"),
        Paste,
        Edit::Paste,
        "mod-v",
    );
    let all = place(30, 10);
    menus.edit(
        all,
        Text::new("menu.edit.select_all"),
        SelectAll,
        Edit::SelectAll,
        "mod-a",
    );
}
