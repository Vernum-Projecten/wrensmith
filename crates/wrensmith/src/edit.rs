// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edit commands that act on what has the focus. The focused part handles them.

use gpui_kit::component::input::{Copy, Cut, Paste, Redo, SelectAll, Undo};

use crate::menus::{Edit, MenuName, Menus, Place};
use crate::texts;

pub(crate) fn add_items(menus: &mut Menus) {
    let place = |group, order| Place(MenuName::Edit, group, order);
    menus.edit(place(10, 10), texts::UNDO, Undo, Edit::Undo, "mod-z");
    menus.edit(place(10, 20), texts::REDO, Redo, Edit::Redo, "mod-shift-z");
    menus.edit(place(20, 10), texts::CUT, Cut, Edit::Cut, "mod-x");
    menus.edit(place(20, 20), texts::COPY, Copy, Edit::Copy, "mod-c");
    menus.edit(place(20, 30), texts::PASTE, Paste, Edit::Paste, "mod-v");
    let all = place(30, 10);
    menus.edit(all, texts::SELECT_ALL, SelectAll, Edit::SelectAll, "mod-a");
}
