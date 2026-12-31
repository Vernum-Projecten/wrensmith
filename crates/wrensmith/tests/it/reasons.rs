// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A button that is off says why, to the eye and to a screen reader.
//!
//! The lint for `Disableable::disabled` in `clippy.toml` finds a new button without a reason.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::test::{TestEventExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, AppContext, TestAppContext, VisualTestContext};

use crate::drawn::Drawn;
use crate::person::{MAIN, act, click, look, new_desk, open_folder, read, start, wait_id};

/// Returns what a screen reader says about a button besides its name.
fn description(name: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Option<String> {
    VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    cx.run_until_parked();
    let tree = look(window, cx, |window| window.debug_a11y_tree_json().unwrap()).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values();
    let mut buttons = nodes.filter(|node| node["aria"]["label"] == name);
    let button = buttons.next().unwrap_or_else(|| panic!("no button {name}"));
    button["aria"]["description"]
        .as_str()
        .map(ToOwned::to_owned)
}

/// Asserts that the button is off, and that its tip and a screen reader say why.
fn assert_says(
    (id, name): (&'static str, &str),
    why: &str,
    window: AnyWindowHandle,
    drawn: &Arc<Drawn>,
    cx: &mut TestAppContext,
) {
    let is_off = look(window, cx, |window| window.find(id).disabled());
    assert_eq!(is_off, Some(Some(true)), "{id} is off");
    assert_eq!(description(name, window, cx).as_deref(), Some(why));
    drawn.take();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let place = window.find(id).bounds().center();
        window.pointer_move(place, None, cx);
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(2));
    read(cx);
    look(window, cx, |_| ()).unwrap();
    let texts: String = drawn.take().into_iter().collect();
    assert!(texts.contains(why), "the tip of {id}: {texts}");
}

#[test]
fn the_button_that_runs_the_game_says_why_it_cannot() {
    let (mut cx, drawn) = Drawn::context();
    let cx = &mut cx;
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    let why = "You can run the game after you trust this project.";
    assert_says(("bar-run", "Run the game"), why, window, &drawn, cx);
    cx.quit();
}

#[test]
fn a_layout_without_a_name_says_that_it_needs_one() {
    let (mut cx, drawn) = Drawn::context();
    let cx = &mut cx;
    let desk = new_desk();
    let folder = desk.game("herd", MAIN).unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("open-without-trust", cx);
    let window = wait_id("bar-run", cx);
    act(window, "layout::Save", cx);
    wait_id("save", cx);
    let why = "Type a name first.";
    assert_says(("save", "Save"), why, window, &drawn, cx);
    cx.quit();
}
