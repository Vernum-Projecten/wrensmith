// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The palette in a real window.

use std::path::Path;

use gpui_kit::component::WindowExt;
use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{Action, AnyWindowHandle, AppContext, Role, TestAppContext};

use super::{OpenPalette, entries};
use crate::menus::Menus;
use crate::messages::tests::live_words;
use crate::panels::tests::add_all;
use crate::panels::{NextTab, Toggle};
use crate::process::tests::start_in_front;
use crate::theme::{Contrast, look};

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
    cx.dispatch_action(window, toggle);
    cx.run_until_parked();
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
            let found: Vec<_> = entries(&before, window, cx)
                .into_iter()
                .map(|entry| (entry.name, entry.place, entry.keys.is_some()))
                .collect();
            let menus = cx.global::<Menus>();
            let has_keys = |action: &dyn Action| {
                let mut shortcuts = menus.shortcuts().iter();
                shortcuts.any(|it| it.action().partial_eq(action))
            };
            let items = menus.items().iter();
            let wanted: Vec<_> = items
                .filter_map(|item| {
                    let action = item.action()?;
                    let is_itself = action.partial_eq(&OpenPalette);
                    let place = item.place().0.text();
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
            let entries = entries(&before, window, cx);
            let entry = entries.iter().find(|it| it.action.partial_eq(action));
            entry.unwrap().is_available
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
