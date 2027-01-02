// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The row of menus in the window, for somebody who works in it with the keyboard (Q-8).

use gpui_kit::test::TestQueryExt;
use gpui_kit::{AnyWindowHandle, AppContext, NoAction, OperatingSystem, Role, TestAppContext};
use wrensmith::menus::{self, MenuName, Menus, Name, Place};

use crate::desk::Desk;
use crate::focus::focused;
use crate::person::*;
use crate::scenes::{open_with_the_tree, prepare};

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

/// Opens the start screen with the row, also on a Mac, and goes to a title with the keyboard.
fn on_title(title: &str, cx: &mut TestAppContext) -> (Desk, AnyWindowHandle) {
    cx.set_global(Menus::new(OperatingSystem::Linux));
    let desk = new_desk();
    start(&desk, cx);
    let window = wait_id("home", cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    for _ in 0..80 {
        if is_on(title, window, cx) {
            return (desk, window);
        }
        press(window, "tab", cx);
    }
    panic!("the Tab key never came to {title}");
}

#[gpui_kit::test]
fn two_changes_before_the_row_is_drawn_are_both_in_it(cx: &mut TestAppContext) {
    let (_desk, window) = on_title("View", cx);
    cx.update_window(window, |_, window, cx| {
        let [dark, larger] = ["wrensmith::Dark", "wrensmith::Larger"]
            .map(|name| cx.build_action(name, None).unwrap());
        window.dispatch_action(dark, cx);
        window.defer(cx, |window, cx| {
            window.defer(cx, |window, cx| {
                window.defer(cx, |window, cx| window.dispatch_action(larger, cx));
            });
        });
    })
    .unwrap();
    step(cx);
    assert!(is_on("View", window, cx), "{}", focused(window, cx));
    press(window, "enter", cx);
    assert!(!item("Normal size", window, cx).0, "the text is larger");
    cx.quit();
}

#[gpui_kit::test]
fn fewer_titles_leave_the_focus_on_the_same_one(cx: &mut TestAppContext) {
    let (_desk, window) = on_title("Help", cx);
    cx.update(|cx| {
        cx.set_global(Menus::new(OperatingSystem::Linux));
        menus::add(cx, |menus| {
            for menu in [MenuName::File, MenuName::Help] {
                menus.item(Place(menu, 10, 10), Name::Foreign("x".into()), NoAction);
            }
        });
    });
    step(cx);
    assert!(is_on("Help", window, cx), "{}", focused(window, cx));
    press(window, "right", cx);
    let titles = look(window, cx, |window| {
        window.find_all_by_role(Role::MenuItem).len()
    });
    assert_eq!(titles, Some(2), "the titles of before are gone");
    cx.quit();
}

/// The panels of a real project, and the menu that says which of them are there.
#[gpui_kit::test]
fn the_view_menu_has_a_check_at_what_the_window_shows(cx: &mut TestAppContext) {
    cx.set_global(Menus::new(OperatingSystem::Linux));
    let (desk, folder) = prepare(&[]);
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    let is_checked = |name: &str, cx: &mut TestAppContext| {
        let checked = look(window, cx, |window| {
            let items = window.find_all_by_role(Role::MenuItem);
            let mut items = items.iter().filter(|item| item.label() == Some(name));
            items.next().unwrap().checked() == Some(true)
        });
        checked.unwrap()
    };
    let checked = |names: &[&str], cx: &mut TestAppContext| {
        open_view(window, cx);
        let checked: Vec<_> = names.iter().map(|name| is_checked(name, cx)).collect();
        press(window, "escape", cx);
        checked
    };
    let sides = ["Left side", "Right side", "Bottom"];
    assert_eq!(checked(&sides, cx), [true, true, true]);
    act(window, "panel::ToggleRightSide", cx);
    step(cx);
    assert_eq!(checked(&sides, cx), [true, false, true]);

    open_view(window, cx);
    for _ in 0..40 {
        if item("Place of the bottom", window, cx).1 {
            break;
        }
        press(window, "down", cx);
    }
    press(window, "right", cx);
    assert!(is_checked("Below the left side and the middle", cx));
    assert!(!is_checked("Below everything", cx));
    cx.quit();
}
