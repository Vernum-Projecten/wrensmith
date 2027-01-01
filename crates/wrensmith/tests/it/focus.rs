// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Somebody who works with the keyboard alone sees where they are, at every stop of the Tab key (Q-8).

use std::collections::BTreeSet;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Quad, ScaledPixels, TestAppContext, VisualTestContext,
};
use serde_json::Value;

use crate::desk::write;
use crate::person::*;
use crate::stand_in::{StandIn, offered};

/// Returns the name and the role of what has the focus.
fn focused(window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    let tree = cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.debug_a11y_tree_json()
    });
    let tree: Value = serde_json::from_str(&tree.unwrap().unwrap()).unwrap();
    let id = tree["gpui_focus"].as_str().unwrap_or_default();
    let node = &tree["nodes"][id];
    let [role, name] = ["role", "label"].map(|what| node["aria"][what].as_str());
    format!("{role:?} {name:?} {}", node["element_id"])
}

/// Whether a ring or a line in the colour of the focus is drawn, and nothing cuts it off.
fn is_seen(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let ring = cx.theme().ring;
        let quads = window.painted_quads();
        let is_line = |quad: &Quad| {
            quad.background == ring.into()
                && quad.content_mask.bounds.intersect(&quad.bounds) == quad.bounds
        };
        if quads.iter().any(is_line) {
            return true;
        }
        let rings = quads.iter().filter(|quad| {
            let colour = quad.border_color;
            quad.border_widths.top.as_f32() > 0.
                && [0.5, 1.].map(|part| ring.alpha(part)).contains(&colour)
        });
        // GPUI draws one in parts, each with the piece of it that the part shows.
        let mut shown: Vec<(Bounds<ScaledPixels>, Bounds<ScaledPixels>)> = Vec::new();
        for quad in rings {
            let piece = quad.content_mask.bounds.intersect(&quad.bounds);
            match shown.iter_mut().find(|(whole, _)| *whole == quad.bounds) {
                Some((_, all)) => *all = all.union(&piece),
                None => shown.push((quad.bounds, piece)),
            }
        }
        shown.iter().any(|(whole, all)| {
            [
                all.left() - whole.left(),
                all.top() - whole.top(),
                whole.right() - all.right(),
                whole.bottom() - all.bottom(),
            ]
            .iter()
            .all(|missing| missing.as_f32() < 1.)
        })
    })
    .unwrap()
}

/// Goes through the window with the Tab key, and returns the stops at which nobody sees the focus.
pub(crate) fn lost(at: &str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Vec<String> {
    let mut stops = BTreeSet::new();
    let mut lost = Vec::new();
    for _ in 0..60 {
        press(window, "tab", cx);
        let stop = focused(window, cx);
        if !stops.insert(stop.clone()) {
            break;
        }
        // A tab has an inner shadow, and GPUI tells a test nothing of shadows.
        if !stop.contains("Tab\"") && !is_seen(window, cx) {
            lost.push(format!("{at}: {stop}"));
        }
    }
    assert!(stops.len() > 2, "{at}: {stops:?}");
    lost
}

#[gpui_kit::test]
fn every_stop_of_the_tab_key_is_seen(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    desk.updater = Some(Arc::new(StandIn::new(offered())).updater());
    let folder = desk.game("herd", MAIN).unwrap();
    write(&folder.join("assets/island.bsn"), "").unwrap();
    remember(&desk, std::slice::from_ref(&folder));
    start(&desk, cx);
    let home = wait_id("home", cx);
    let mut all = lost("start screen", home, cx);
    act(home, "wrensmith::NewProject", cx);
    all.extend(lost("new project", home, cx));
    act(home, "wrensmith::ShowComputer", cx);
    all.extend(lost("computer", home, cx));
    act(home, "wrensmith::ShowProjects", cx);
    click("update", cx);
    all.extend(lost("update", home, cx));
    press(home, "escape", cx);
    act(home, "wrensmith::EditorSettings", cx);
    let settings = wait_id("text-size", cx);
    all.extend(lost("settings", settings, cx));
    open_folder(&folder, cx);
    wait_id("trust", cx);
    all.extend(lost("trust", home, cx));
    click("open-without-trust", cx);
    let project = wait_words("island.bsn", cx);
    all.extend(lost("project", project, cx));
    // GPUI Kit 1.2.0 makes this list itself and cuts the ring off. This says when it does no longer.
    let known = all
        .iter()
        .position(|stop| stop.starts_with("settings: Some(\"Tree\")"));
    all.remove(known.unwrap());
    assert!(all.is_empty(), "{all:#?}");
}

/// The questions and the windows that open seldom.
#[gpui_kit::test]
fn every_answer_to_a_question_is_seen(cx: &mut TestAppContext) {
    let desk = new_desk();
    let both = desk.games().join("both");
    for name in ["client", "editor"] {
        let text = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n[dependencies]\nbevy = \"0.20\"\n"
        );
        write(&both.join(name).join("Cargo.toml"), &text).unwrap();
        write(&both.join(name).join("src/main.rs"), "fn main() {}\n").unwrap();
    }
    let text = "[workspace]\nmembers = [\"client\", \"editor\"]\n";
    write(&both.join("Cargo.toml"), text).unwrap();
    start(&desk, cx);
    let home = wait_id("home", cx);
    let mut all = Vec::new();
    open_folder(&both.join("client"), cx);
    wait_id("way", cx);
    all.extend(lost("part of a workspace", home, cx));
    click("way", cx);
    wait_words("This folder has several games.", cx);
    all.extend(lost("several games", home, cx));
    press(home, "escape", cx);
    act(home, "wrensmith::About", cx);
    let about = wait_id("copy", cx);
    all.extend(lost("about", about, cx));
    assert!(all.is_empty(), "{all:#?}");
}
