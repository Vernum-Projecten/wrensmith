// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The menu of projects at the top left of a project window (PRJ-2, DSK-9).

use std::fs;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext};

use crate::person::*;
use crate::scenes::open_and_trust;

fn is_open(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    look(window, cx, |window| {
        window.try_find("projects-to-choose").is_some()
    }) == Some(true)
}

fn open_menu(window: AnyWindowHandle, cx: &mut TestAppContext) {
    let button = center("project-menu", window, cx);
    click_at(window, button, cx);
    wait_so("the menu", cx, |cx| is_open(window, cx));
}

fn type_text(text: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    for key in text.chars() {
        press(window, &key.to_string(), cx);
    }
}

fn says(text: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    words(window, cx).iter().any(|said| said.contains(text))
}

/// With the keyboard alone, from one project to another and back.
#[gpui_kit::test]
fn the_menu_leads_from_one_project_to_another(cx: &mut TestAppContext) {
    let desk = new_desk();
    let games = ["ark", "flock", "herd"].map(|name| desk.game(name, MAIN).unwrap());
    remember(&desk, &games);
    let [ark, flock, herd] = games;
    fs::remove_dir_all(ark).unwrap();
    start(&desk, cx);
    let first = open_and_trust(&herd, cx);

    open_menu(first, cx);
    for text in ["Open now", "Opened before", "in this window"] {
        assert!(says(text, first, cx), "{text}: {:?}", words(first, cx));
    }
    wait_so("the folder that is gone", cx, |cx| {
        says("The folder is gone", first, cx)
    });
    let size = |cx: &mut TestAppContext| {
        look(first, cx, |window| {
            window.find("projects-to-choose").bounds()
        })
        .unwrap()
    };
    let before = size(cx);
    type_text("flo", first, cx);
    assert_eq!(size(cx), before, "a search moves nothing");
    assert!(!says("The folder is gone", first, cx));
    press(first, "enter", cx);
    assert!(!is_open(first, cx));
    let asks = wait_id("trust", cx);
    assert!(says(&shown(&desk, &flock), asks, cx));
    click("trust", cx);
    wait_so("the second project", cx, |cx| {
        let windows = cx.windows();
        let has_project = |window: &AnyWindowHandle| {
            look(*window, cx, |window| !window.find_all("project").is_empty()) == Some(true)
        };
        windows.into_iter().filter(has_project).count() == 2
    });
    let second = cx.windows().into_iter().find(|window| *window != first);
    let second = second.unwrap();

    // Enter leads to the other project, and its window is there already.
    cx.update_window(second, |_, window, _| window.activate_window())
        .unwrap();
    open_menu(second, cx);
    press(second, "enter", cx);
    wait_so("the first window in front", cx, |cx| {
        cx.update(|cx| cx.active_window()) == Some(first)
    });
    assert_eq!(cx.windows().len(), 2);
}

#[gpui_kit::test]
fn the_menu_has_the_ways_to_all_projects_and_to_a_new_one(cx: &mut TestAppContext) {
    let desk = new_desk();
    let herd = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&herd, cx);
    open_menu(window, cx);
    type_text("zebra", window, cx);
    assert!(says("No project here has “zebra”", window, cx));
    // Nothing is chosen, so nothing happens.
    press(window, "enter", cx);
    assert!(is_open(window, cx));
    press(window, "escape", cx);
    wait_so("the end of the menu", cx, |cx| !is_open(window, cx));

    // The search is empty the next time.
    open_menu(window, cx);
    assert!(says("herd, ", window, cx) && !says("zebra", window, cx));
    press(window, "tab", cx);
    press(window, "enter", cx);
    let home = wait_id("create", cx);
    press(home, "escape", cx);
    wait_id("projects", cx);
    assert_eq!(cx.windows().len(), 2, "the project stays open");
}
