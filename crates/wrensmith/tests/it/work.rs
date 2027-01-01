// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The list of background work: what runs in every window, how to stop it, and what came of it (DSK-10).

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AnyWindowHandle, TestAppContext, WindowId};
use wrensmith_update::{Problem, Step};

use crate::desk::{Desk, write};
use crate::person::*;
use crate::stand_in::{StandIn, failed, loading, offered, preparing, ready};

/// Opens a project whose build waits for the file `go`, and returns its window.
fn build_that_waits(
    name: &str,
    desk: &Desk,
    cx: &mut TestAppContext,
) -> (PathBuf, AnyWindowHandle) {
    let folder = desk.game(name, MAIN).unwrap();
    write(&folder.join("build.rs"), TRAP).unwrap();
    open_folder(&folder, cx);
    let before: Vec<WindowId> = cx
        .windows()
        .iter()
        .map(AnyWindowHandle::window_id)
        .collect();
    click("trust", cx);
    let window = wait_for("a new window", cx, |window| {
        !before.contains(&window.window_handle().window_id())
            && !window.find_all("project").is_empty()
    });
    wait_so("the trap", cx, |_| folder.join("ran").exists());
    (folder, window)
}

/// Clicks the button at the start of the bar of a window.
fn turn_list(window: AnyWindowHandle, cx: &mut TestAppContext) {
    let button = center("work", window, cx);
    click_at(window, button, cx);
    step(cx);
}

/// Clicks a button of one row, such as the second one that stops something.
fn click_in_row(
    button: &'static str,
    row: usize,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    let place = look(window, cx, |window| {
        window.find((button, row)).bounds().center()
    });
    click_at(window, place.unwrap(), cx);
}

fn says(window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    words(window, cx).join("\n")
}

fn wait_says(window: AnyWindowHandle, text: &str, cx: &mut TestAppContext) {
    wait_so(text, cx, |cx| says(window, cx).contains(text));
}

/// The list is the same in every window, so work can be stopped from each of them.
#[gpui_kit::test]
fn the_build_of_another_window_can_be_stopped(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let (herd, first) = build_that_waits("herd", &desk, cx);
    wait_says(first, "Background work, 1 running", cx);
    act(first, "wrensmith::ShowProjects", cx);
    let (flock, second) = build_that_waits("flock", &desk, cx);
    wait_says(second, "Background work, 2 running", cx);

    turn_list(second, cx);
    let said = says(second, cx);
    for text in ["Building the game", "herd, ", "flock, ", "Busy for "] {
        assert!(said.contains(text), "{text} is missing: {said}");
    }
    // The oldest stands first, and that is the one of the other window.
    click_in_row("stop-work", 0, second, cx);
    wait_says(first, "The build is stopped", cx);
    wait_says(second, "You stopped the build", cx);
    wait_says(second, "Background work, 1 running", cx);
    assert!(!says(second, cx).contains("The build is stopped"));

    fs::write(flock.join("go"), "").unwrap();
    wait_work("The game is built", cx);
    wait_says(second, "flock, in ", cx);
    assert!(!herd.join("go").exists());

    click("clear-work", cx);
    wait_says(second, "Nothing is running", cx);
    press(second, "escape", cx);
    assert!(!says(second, cx).contains("Nothing is running"));

    // The menu opens it in the window in front, and the keyboard is in the list then.
    act(first, "wrensmith::ShowBackgroundWork", cx);
    let front = cx.update(|cx| cx.active_window()).unwrap();
    wait_says(front, "Nothing is running", cx);
    press(front, "escape", cx);
    assert!(!says(front, cx).contains("Nothing is running"));
}

/// Somebody who works elsewhere still has to hear of it, and then finds the place.
#[gpui_kit::test]
fn a_failure_waits_until_somebody_looks_and_leads_to_its_place(cx: &mut TestAppContext) {
    let desk = new_desk();
    let folder = desk.game("herd", "fn main() { nothing() }\n").unwrap();
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_work("The build failed", cx);
    wait_says(window, "Background work, 1 failed", cx);
    turn_list(window, cx);
    let said = says(window, cx);
    assert!(
        said.contains("herd, 1 error. Repair it, and build again. "),
        "{said}"
    );
    assert!(
        !said.contains("1 failed"),
        "somebody looks at it now: {said}"
    );
    click_in_row("work-way", 0, window, cx);
    wait_so("the panel with the error", cx, |cx| {
        look(window, cx, |window| !window.find_all("problems").is_empty()) == Some(true)
    });

    // The window of the project can be gone, and the row still leads there.
    act(window, "wrensmith::CloseProject", cx);
    let home = wait_id("home", cx);
    turn_list(home, cx);
    click_in_row("work-way", 0, home, cx);
    wait_id("project", cx);
}

/// A build with its window goes away without an order of a person.
#[gpui_kit::test]
fn a_closed_window_leaves_its_build_in_the_list(cx: &mut TestAppContext) {
    let desk = new_desk();
    start(&desk, cx);
    let (_herd, window) = build_that_waits("herd", &desk, cx);
    act(window, "wrensmith::CloseProject", cx);
    let home = wait_id("home", cx);
    turn_list(home, cx);
    wait_says(home, "The build has stopped", cx);
    assert!(!says(home, cx).contains("You stopped the build"));
}

/// A new version comes in without a window, and everything about it stands in the list.
#[gpui_kit::test]
fn a_new_version_stands_in_the_list_from_its_download_on(cx: &mut TestAppContext) {
    let mut desk = new_desk();
    let updater = Arc::new(StandIn::new(offered()));
    desk.updater = Some(updater.updater());
    start(&desk, cx);
    let home = wait_id("home", cx);
    turn_list(home, cx);
    assert!(says(home, cx).contains("Nothing is running"));

    updater.becomes(&loading(31_000_000, Some(48_200_000)));
    wait_says(home, "Getting Wrensmith 0.3.0 ready", cx);
    assert!(says(home, cx).contains("31 of 48 MB"));
    click_in_row("stop-work", 0, home, cx);
    assert_eq!(updater.wanted(), ["stop"]);

    updater.becomes(&preparing());
    wait_says(home, "Checking the download", cx);
    let stops = look(home, cx, |window| {
        window.find_all(("stop-work", 0_usize)).len()
    });
    assert_eq!(stops, Some(0), "it ends by itself");
    updater.becomes(&ready());
    wait_says(home, "ready", cx);
    updater.becomes(&failed(Step::Download, Problem::NoAnswer("no".into())));
    // Nothing was on its way any more, so nothing failed.
    assert!(!says(home, cx).contains("was not downloaded"));

    updater.becomes(&loading(1, None));
    wait_says(home, "1 MB so far", cx);
    updater.becomes(&failed(Step::Download, Problem::NoAnswer("no".into())));
    wait_says(home, "Wrensmith 0.3.0 was not downloaded", cx);
    click_in_row("work-way", 0, home, cx);
    assert_eq!(updater.wanted(), ["download"]);
}
