// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The library of a game that another Wrensmith made, from the first look to the change and back (#443).

use std::fs;
use std::path::{Path, PathBuf};

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, AppContext, OwnedMenuItem, TestAppContext};

use crate::desk::{Desk, write};
use crate::person::*;

const REPOSITORY: &str = "https://github.com/Vernum-Projecten/wrensmith";
const NOW: &str = env!("CARGO_PKG_VERSION");

fn line(rest: &str) -> String {
    format!("wrensmith_loader = {{ git = \"{REPOSITORY}\", {rest} }} # scenes")
}

/// Writes a game with this line in its `Cargo.toml`, and returns its folder and that file.
fn game(desk: &Desk, line: &str) -> (PathBuf, PathBuf) {
    let folder = desk.real_game("herd", "0.20").unwrap();
    let file = folder.join("Cargo.toml");
    let text = fs::read_to_string(&file).unwrap();
    write(&file, &format!("{text}{line}\n")).unwrap();
    (folder, file)
}

fn open(folder: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
    open_folder(folder, cx);
    click("trust", cx);
    let window = wait_id("project", cx);
    wait_work("The build failed", cx);
    window
}

fn has(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    look(window, cx, |window| !window.find_all(id).is_empty()) == Some(true)
}

pub(crate) fn wait_gone(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_so(&format!("the end of {id}"), cx, |cx| !has(id, window, cx));
}

/// Returns whether the panel with the problems names the older library.
fn is_a_problem(window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    act_open("problems", window, cx);
    wait_id("problems", cx);
    let said = words(window, cx).join("\n");
    act_open("game", window, cx);
    said.contains("This game has version 0.0.9 of the Wrensmith library")
}

fn act_open(tab: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let data = serde_json::json!({ "tab": tab });
        let action = cx.build_action("panel::Open", Some(data)).unwrap();
        window.dispatch_action(action, cx);
    })
    .unwrap();
    step(cx);
}

#[gpui_kit::test]
fn a_person_sees_the_line_and_agrees_and_can_take_it_back(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (folder, file) = game(&desk, &line("tag = \"v0.0.9\", features = [\"models\"]"));
    let old = fs::read_to_string(&file).unwrap();
    start(&desk, cx);
    let window = open(&folder, cx);
    wait_id("note-library", cx);
    assert!(is_a_problem(window, cx));
    click("see-library", cx);
    wait_id("change-line", cx);
    let said = words(window, cx).join("\n");
    for part in [
        "features = [\"models\"]",
        "tag = \"v0.0.9\"",
        &format!("tag = \"v{NOW}\""),
        "The next build takes longer",
    ] {
        assert!(said.contains(part), "{part} is not in {said}");
    }
    let places = |cx: &mut TestAppContext| {
        look(window, cx, |window| {
            ["copy-line", "not-now", "change-line"].map(|id| window.find(id).bounds())
        })
    };
    let before = places(cx);
    click("copy-line", cx);
    wait_words("Copied", cx);
    assert_eq!(places(cx), before, "nothing moves");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    let new = line(&format!("tag = \"v{NOW}\", features = [\"models\"]"));
    assert_eq!(copied.as_deref(), Some(&*new));
    press(window, "escape", cx);
    wait_gone("change-line", window, cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), old, "nobody agreed yet");

    act(window, "wrensmith::UpdateLibrary", cx);
    wait_id("change-line", cx);
    // The focus is on the main button.
    press(window, "enter", cx);
    wait_id("take-library-back", cx);
    wait_gone("change-line", window, cx);
    let now = fs::read_to_string(&file).unwrap();
    assert_eq!(now, old.replace("v0.0.9", &format!("v{NOW}")));
    assert!(!is_a_problem(window, cx));

    // The button and the menu name the version.
    let back = "Go back to version 0.0.9 of the library";
    assert!(words(window, cx).iter().any(|text| text == back));
    let in_menu = |cx: &mut TestAppContext| {
        let menus = cx.update(|cx| cx.get_menus()).unwrap();
        let game = menus.iter().find(|menu| menu.name == "Game").unwrap();
        let mut items = game.items.iter();
        items.any(|item| matches!(item, OwnedMenuItem::Action { name, .. } if name == back))
    };
    assert!(in_menu(cx));
    act(window, "wrensmith::TakeLibraryBack", cx);
    wait_gone("note-library", window, cx);
    assert!(!in_menu(cx));
    assert_eq!(fs::read_to_string(&file).unwrap(), old);
    wait_so("the problem", cx, |cx| is_a_problem(window, cx));
}

#[gpui_kit::test]
fn not_now_is_remembered_and_the_command_still_works(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (folder, file) = game(&desk, &line("tag = \"v0.0.9\""));
    let old = fs::read_to_string(&file).unwrap();
    start(&desk, cx);
    let window = open(&folder, cx);
    click("refuse-library", cx);
    wait_gone("note-library", window, cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    open_folder(&folder, cx);
    let window = wait_work("The build failed", cx);
    wait_so("the problem", cx, |cx| is_a_problem(window, cx));
    assert!(!has("note-library", window, cx), "it asked before");
    assert_eq!(fs::read_to_string(&file).unwrap(), old);
    act(window, "wrensmith::UpdateLibrary", cx);
    click("change-line", cx);
    wait_id("take-library-back", cx);
    assert_ne!(fs::read_to_string(&file).unwrap(), old);
}

#[gpui_kit::test]
fn a_file_that_changed_is_not_written(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (folder, file) = game(&desk, &line("tag = \"v0.0.9\""));
    start(&desk, cx);
    let window = open(&folder, cx);
    click("see-library", cx);
    wait_id("change-line", cx);
    let other = format!("# mine\n{}", fs::read_to_string(&file).unwrap());
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    read(cx);
    let at = center("change-line", window, cx);
    // It changes at the moment of the click. With more time the question shows the new file by itself.
    fs::write(&file, &other).unwrap();
    click_at(window, at, cx);
    wait_words(
        "Cargo.toml has changed since you saw it, so nothing was written. Look at the line again.",
        cx,
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), other);
    // The question shows the file as it is now, one line lower, and the person can agree to that.
    wait_so("the new place of the line", cx, |cx| {
        words(window, cx).join("\n").contains("Old line 8: ")
    });
    click("change-line", cx);
    wait_id("take-library-back", cx);
    wait_gone("change-line", window, cx);
    let now = fs::read_to_string(&file).unwrap();
    assert_eq!(now, other.replace("v0.0.9", &format!("v{NOW}")));

    let other = format!("{now}# mine too\n");
    fs::write(&file, &other).unwrap();
    click("take-library-back", cx);
    wait_so("the reason", cx, |cx| {
        words(window, cx)
            .join("\n")
            .contains("has changed since then, so nothing was written")
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), other);
}

#[gpui_kit::test]
fn a_newer_library_stays_and_the_app_says_what_fits_it(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (folder, file) = game(&desk, &line("tag = \"v9.0.0\""));
    let old = fs::read_to_string(&file).unwrap();
    start(&desk, cx);
    let window = open(&folder, cx);
    wait_id("look-for-updates", cx);
    let said = words(window, cx).join("\n");
    assert!(said.contains("so a newer Wrensmith fits it"), "{said}");
    act(window, "wrensmith::UpdateLibrary", cx);
    step(cx);
    assert!(!has("change-line", window, cx));
    assert_eq!(fs::read_to_string(&file).unwrap(), old);
}

#[gpui_kit::test]
fn nothing_is_said_about_a_line_of_the_person_or_without_trust(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (folder, file) = game(&desk, &line("branch = \"main\""));
    start(&desk, cx);
    let window = open(&folder, cx);
    for _ in 0..10 {
        step(cx);
    }
    assert!(!has("note-library", window, cx));
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("branch = \"main\"", "tag = \"v0.0.9\"")).unwrap();
    act(window, "wrensmith::StopTrusting", cx);
    cx.update_window(window, |_, window, _| window.activate_window())
        .unwrap();
    for _ in 0..10 {
        step(cx);
    }
    assert!(!has("note-library", window, cx));
}

/// A build that runs uses the old line, so it begins again. One that the person stopped stays so.
#[cfg(unix)]
#[gpui_kit::test]
fn a_build_that_runs_begins_again_with_the_new_line(cx: &mut TestAppContext) {
    let desk = new_desk();
    let (folder, _) = game(&desk, &line("tag = \"v0.0.9\""));
    let (starts, goes_on) = (desk.path("starts"), desk.path("goes-on"));
    let real = std::env::var("CARGO").unwrap();
    let script = format!(
        "if [ \"$1\" = build ]; then\n  grep -o 'tag = \"[^\"]*' Cargo.toml >> '{}'\n  \
         while ! [ -e '{}' ]; do sleep 0.05; done\nfi\nexec '{real}' \"$@\"",
        starts.display(),
        goes_on.display()
    );
    desk.script("tools/cargo", &script).unwrap();
    let begun = || {
        let text = fs::read_to_string(&starts).unwrap_or_default();
        text.replace("tag = \"", "")
    };
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_id("note-library", cx);
    wait_so("the first build", cx, |_| begun() == "v0.0.9\n");
    click("see-library", cx);
    click("change-line", cx);
    let both = format!("v0.0.9\nv{NOW}\n");
    wait_so("the second build", cx, |_| begun() == both);
    act(window, "wrensmith::StopBuild", cx);
    wait_words("The build is stopped", cx);
    click("take-library-back", cx);
    wait_gone("note-library", window, cx);
    for _ in 0..20 {
        step(cx);
    }
    assert_eq!(begun(), both, "the person wanted no build");
    fs::write(&goes_on, "").unwrap();
}
