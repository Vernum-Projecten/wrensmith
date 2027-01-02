// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The palette in a real window.

#![expect(clippy::disallowed_methods, reason = "a click has its place in pixels")]

use std::iter;
use std::path::Path;

use gpui_kit::component::{ActiveTheme, WindowExt};
use gpui_kit::test::{TestEventExt, TestQueryExt, TestWindowExt};
use gpui_kit::{
    Action, AnyWindowHandle, AppContext, Bounds, MouseButton, Pixels, Point, Role, ScaledPixels,
    TestAppContext, point, px,
};

use super::{OpenPalette, entries};
use crate::menus::{Menus, Shortcut};
use crate::messages::tests::live_words;
use crate::panels::tests::add_all;
use crate::panels::{NextTab, Toggle};
use crate::process::tests::start_in_front;
use crate::theme::tests::THEMES_OF_WINDOWS;
use crate::theme::{Contrast, look, told};
use wrensmith_desktop::look::{self as desktop, SystemLook};

fn start(around: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
    start_in_front(around, add_all, cx)
}

fn press(window: AnyWindowHandle, keys: &str, cx: &mut TestAppContext) {
    cx.simulate_keystrokes(window, keys);
    cx.run_until_parked();
    // The dialog leaves with a short movement.
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
}

fn open(window: AnyWindowHandle, cx: &mut TestAppContext) {
    let keys = if cfg!(target_os = "macos") {
        "cmd-shift-p"
    } else {
        "ctrl-shift-p"
    };
    press(window, keys, cx);
    assert!(is_open(window, cx));
}

fn is_open(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    cx.update_window(window, |_, window, cx| window.has_active_dialog(cx))
        .unwrap()
}

fn click(window: AnyWindowHandle, at: Point<Pixels>, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.pointer_move(at, None, cx);
        window.pointer_down(at, MouseButton::Left, cx);
        window.pointer_up(at, MouseButton::Left, cx);
    })
    .unwrap();
    cx.run_until_parked();
}

/// A click beside a command, or on a grey one, is no reason to type somewhere else.
#[gpui_kit::test]
fn typing_goes_on_after_a_click_that_runs_nothing(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    open(window, cx);
    press(window, "n e x t space t a b", cx);
    let grey = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all_by_role(Role::ListBoxOption)[0].bounds()
    });
    let grey = grey.unwrap();
    click(window, grey.center(), cx);
    press(window, "z z z z", cx);
    assert_eq!(listed(window, cx), [""; 0], "the letters arrived");
    press(window, "backspace backspace backspace backspace", cx);
    // The line with the keys is below the list.
    click(window, grey.center() + point(px(0.), grey.size.height), cx);
    press(window, "z z z z", cx);
    assert_eq!(listed(window, cx), [""; 0], "the letters arrived");
}

/// The arrow keys reach what cannot run now, so that a person learns that it exists.
#[gpui_kit::test]
fn the_arrow_keys_reach_a_grey_command(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    open(window, cx);
    press(window, "n e x t space t a b", cx);
    press(window, "down", cx);
    let selected = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all_by_role(Role::ListBoxOption)[0].selected()
    });
    assert_eq!(selected.unwrap(), Some(true));
    assert_eq!(
        listed(window, cx),
        ["Next tab, not possible now. Click in a panel first."]
    );
}

#[gpui_kit::test]
fn a_command_that_is_on_says_so_once(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    open(window, cx);
    press(window, "s t r o n g", cx);
    press(window, "enter", cx);
    open(window, cx);
    press(window, "s t r o n g", cx);
    assert_eq!(listed(window, cx), ["Strong contrast, on"]);
}

/// A menu that is open would lie on top of the palette.
#[gpui_kit::test]
fn an_open_menu_closes_when_the_palette_opens(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let toggle = Toggle {
        panel: "inspector".into(),
    };
    // It hides the panel, and shows it again with the focus.
    for _ in 0..2 {
        cx.dispatch_action(window, toggle.clone());
        cx.run_until_parked();
    }
    let before = cx.update_window(window, |_, window, cx| window.focused(cx));
    {
        let button = "Settings";
        let at = cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.find_by_label(button).bounds().center()
        });
        click(window, at.unwrap(), cx);
        let menus = |cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                window.find_all_by_role(Role::Menu).len()
            })
            .unwrap()
        };
        assert_eq!(menus(cx), 1, "{button}");
        open(window, cx);
        assert_eq!(menus(cx), 0, "{button}");
        press(window, "a b o u t", cx);
        assert_eq!(listed(window, cx), ["About Wrensmith"], "it has the focus");
        press(window, "escape", cx);
        press(window, "escape", cx);
        let after = cx.update_window(window, |_, window, cx| window.focused(cx));
        assert!(after.unwrap() == *before.as_ref().unwrap(), "{button}");
    }
}

/// GPUI Kit draws the chosen row in grey, and ours has the blue of every other list.
#[gpui_kit::test]
fn the_blue_follows_the_arrow_keys(cx: &mut TestAppContext) {
    follow_the_arrow_keys(desktop::Contrast::Normal, cx);
}

/// The chosen row has no fill there, so only its edge says which command runs.
#[gpui_kit::test]
fn the_edge_follows_the_arrow_keys_in_a_contrast_theme(cx: &mut TestAppContext) {
    let (_, colours) = THEMES_OF_WINDOWS[8];
    follow_the_arrow_keys(desktop::Contrast::Chosen(colours), cx);
}

fn follow_the_arrow_keys(contrast: desktop::Contrast, cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let system = SystemLook {
        contrast,
        ..SystemLook::default()
    };
    cx.update(|cx| told(system, cx));
    open(window, cx);
    let (mut has_mark, mut last) = (false, None);
    // Far enough down for a command that is on, which has a mark at its end.
    let keys = iter::repeat_n("down", 30).chain(["up", "a"]);
    for key in keys {
        press(window, key, cx);
        has_mark |= cx
            .update_window(window, |_, window, cx| {
                window.render_frame(cx);
                // The list only has the rows that are in view.
                let rows = window.find_all_by_role(Role::ListBoxOption);
                let row = rows
                    .iter()
                    .find(|row| row.selected() == Some(true))
                    .unwrap();
                let name = row.label().map(ToOwned::to_owned);
                assert_ne!(name, last, "{key}");
                last.clone_from(&name);
                let quads = window.painted_quads().into_iter();
                let blue = quads.filter(|quad| match contrast {
                    desktop::Contrast::Chosen(_) => {
                        quad.border_color == cx.theme().list_active_border
                            && quad.border_widths.top.as_f32() > 0.
                    }
                    _ => quad.background == cx.theme().list_active.into(),
                });
                // GPUI can draw one of them in several pieces.
                // The icon of the place where the person works is blue too.
                let in_the_list = |quad: &Bounds<_>| quad.left() > ScaledPixels::from(400.);
                let blue = blue.map(|quad| quad.bounds);
                let mut blue: Vec<_> = blue.filter(in_the_list).collect();
                blue.dedup();
                // GPUI Kit draws its own row first, and ours lies over it.
                let quad = *blue.last().unwrap();
                let is_one_row = blue.iter().all(|it| it.top() == quad.top());
                assert!(is_one_row, "{key}: {blue:?}");
                let scale = window.scale_factor();
                let wrong = |one: Pixels, other: Pixels| (one - other).abs() > px(1.);
                let (seen, row) = (quad.map(|it| px(it.as_f32() / scale)), row.bounds());
                let bar = window.rem_size() * super::BAR;
                let is_right = [
                    (seen.left(), row.left()),
                    (seen.right(), row.right() - bar),
                    (seen.top(), row.top()),
                    (seen.bottom(), row.bottom()),
                ];
                let is_right = is_right.into_iter().all(|(one, other)| !wrong(one, other));
                assert!(is_right, "{key}: {seen:?} over {row:?} of {name:?}");
                name.is_some_and(|name| name.ends_with(", on"))
            })
            .unwrap();
    }
    assert!(has_mark, "one of the rows is on");
}

/// Returns the names in the list, as a screen reader hears them.
fn listed(window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let options = window.find_all_by_role(Role::ListBoxOption);
        options
            .iter()
            .filter_map(|option| option.label().map(ToString::to_string))
            .collect()
    })
    .unwrap()
}

#[gpui_kit::test]
fn a_command_is_found_and_runs_where_the_focus_was(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let toggle = Toggle {
        panel: "inspector".into(),
    };
    // It hides the panel, and shows it again with the focus.
    for _ in 0..2 {
        cx.dispatch_action(window, toggle.clone());
        cx.run_until_parked();
    }
    let before = cx.update_window(window, |_, window, cx| window.focused(cx));
    open(window, cx);
    press(window, "s t r o n g", cx);
    assert_eq!(listed(window, cx), ["Strong contrast"]);
    press(window, "enter", cx);
    assert!(!is_open(window, cx));
    assert_eq!(cx.read(look).contrast, Contrast::Strong);
    let after = cx.update_window(window, |_, window, cx| window.focused(cx));
    assert!(after.unwrap() == before.unwrap(), "the focus came back");
}

#[gpui_kit::test]
fn a_command_of_a_panel_acts_on_the_one_with_the_focus(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let toggle = Toggle {
        panel: "console".into(),
    };
    cx.dispatch_action(window, toggle.clone());
    cx.run_until_parked();
    let state = cx.read(|cx| cx.global::<Menus>().state(&toggle));
    assert!(state.unwrap().checked, "it is on the screen");
    open(window, cx);
    press(window, "h i d e space t h i s enter", cx);
    let state = cx.read(|cx| cx.global::<Menus>().state(&toggle));
    assert!(!state.unwrap().checked);
}

#[gpui_kit::test]
fn escape_first_clears_the_words_and_then_closes(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    open(window, cx);
    let all = listed(window, cx);
    press(window, "x y z z y", cx);
    assert_eq!(listed(window, cx), [""; 0]);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find_all_by_role(Role::ListBoxOption).is_empty());
    })
    .unwrap();
    let said = live_words(window, cx);
    assert!(
        said.contains(&"No command has these words".to_owned()),
        "{said:?}"
    );
    press(window, "escape", cx);
    assert!(is_open(window, cx));
    assert_eq!(listed(window, cx), all);
    press(window, "escape", cx);
    assert!(!is_open(window, cx));
}

/// The menus and the palette have one table, so nothing can be in only one of them.
#[gpui_kit::test]
fn every_command_is_in_it_once_with_its_place_and_keys(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let (found, wanted) = cx
        .update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let before = window.focused(cx).unwrap();
            let found: Vec<_> = entries(&before, &|_, _| None, window, cx)
                .into_iter()
                .map(|entry| (entry.name, entry.place, entry.keys.is_some()))
                .collect();
            let menus = cx.global::<Menus>();
            let has_keys = |action: &dyn Action| {
                // The keys of these parts show only while it has the focus.
                let parts = [
                    "SceneView && !Input",
                    "SceneTree && !Input",
                    "SceneList > Input",
                    "Assets && !Input",
                ];
                let counts = |it: &&Shortcut| !parts.contains(&it.context());
                let mut shortcuts = menus.shortcuts().iter().filter(counts);
                shortcuts.any(|it| it.action().partial_eq(action))
            };
            let items = menus.items().iter();
            let wanted: Vec<_> = items
                .filter_map(|item| {
                    let action = item.action()?;
                    let is_itself = action.partial_eq(&OpenPalette);
                    let place = item.menu();
                    (!is_itself).then(|| (item.name(), place, has_keys(action)))
                })
                .collect();
            (found, wanted)
        })
        .unwrap();
    assert_eq!(found, wanted);
    assert!(found.len() > 30, "{found:?}");
    let mut names: Vec<_> = found.iter().map(|(name, place, _)| (name, place)).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), found.len(), "two commands look the same");
}

#[gpui_kit::test]
fn what_cannot_run_now_is_grey_and_does_nothing(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    let available = |cx: &mut TestAppContext, action: &dyn Action| {
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let before = window.focused(cx).unwrap();
            let entries = entries(&before, &|_, _| None, window, cx);
            let entry = entries.iter().find(|it| it.action.partial_eq(action));
            entry.unwrap().now.is_available
        })
        .unwrap()
    };
    // No panel has the focus, so none has a next tab.
    assert!(!available(cx, &NextTab));
    assert!(available(cx, &crate::CloseWindow));
    assert!(available(cx, &crate::About), "the whole app can run it");
    open(window, cx);
    press(window, "n e x t space t a b enter", cx);
    assert!(is_open(window, cx), "Enter on a grey command does nothing");
}

/// A dialog of GPUI Kit has a name only with a title, so the part inside it has one.
#[gpui_kit::test]
fn a_screen_reader_says_what_opened(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let window = start(around.path(), cx);
    open(window, cx);
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find_all_by_role(Role::Search)[0].label(),
            Some("Find a command")
        );
    })
    .unwrap();
}
