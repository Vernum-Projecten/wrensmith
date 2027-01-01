// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The row of menus in the window, for somebody who works in it with the keyboard (Q-8).

use gpui_kit::test::TestQueryExt;
use gpui_kit::{AnyWindowHandle, AppContext, OperatingSystem, Role, TestAppContext};
use wrensmith::menus::Menus;

use crate::focus::focused;
use crate::person::*;

fn is_on(title: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    focused(window, cx).contains(&format!("Some(\"MenuItem\") Some(\"{title}\")"))
}

/// Returns whether an item of the open menu is off, and whether the keys stand on it.
fn item(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> (bool, bool) {
    look(window, cx, |window| {
        let items = window.find_all_by_role(Role::MenuItem);
        let mut items = items.iter().filter(|item| item.label() == Some(name));
        let item = items.next().unwrap();
        (item.disabled() == Some(true), item.selected() == Some(true))
    })
    .unwrap()
}

fn open_view(window: AnyWindowHandle, cx: &mut TestAppContext) {
    for _ in 0..80 {
        if is_on("View", window, cx) {
            press(window, "enter", cx);
            return;
        }
        press(window, "tab", cx);
    }
    panic!("the Tab key never came to the menu");
}

/// The person never leaves the row, so nothing else can be the moment for the new menus.
#[gpui_kit::test]
fn the_menus_are_new_for_somebody_who_stays_in_the_row(cx: &mut TestAppContext) {
    if cfg!(target_os = "macos") {
        cx.set_global(Menus::new(OperatingSystem::Linux));
    }
    let desk = new_desk();
    start(&desk, cx);
    let window = wait_id("home", cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    open_view(window, cx);
    assert!(item("Normal size", window, cx).0, "the text is normal");
    for _ in 0..40 {
        if item("Larger", window, cx).1 {
            break;
        }
        press(window, "down", cx);
    }
    press(window, "enter", cx);
    step(cx);
    assert!(is_on("View", window, cx), "{}", focused(window, cx));
    press(window, "enter", cx);
    assert!(!item("Normal size", window, cx).0, "the text is larger");

    // A change while the menu is open comes when it closes.
    act(window, "wrensmith::NormalSize", cx);
    press(window, "escape", cx);
    step(cx);
    assert!(is_on("View", window, cx), "{}", focused(window, cx));
    press(window, "enter", cx);
    assert!(
        item("Normal size", window, cx).0,
        "the text is normal again"
    );
    press(window, "escape", cx);

    // And one that comes while the focus is on a title.
    act(window, "wrensmith::Larger", cx);
    step(cx);
    assert!(is_on("View", window, cx), "{}", focused(window, cx));
    press(window, "right", cx);
    press(window, "tab", cx);
    assert!(!is_on("View", window, cx), "the keys go on from there");
}
