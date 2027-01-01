// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene that takes long to open, in the list of background work (DSK-10).

use super::kept::wait_without;
use super::*;

/// Opens the list of background work, or closes it.
fn turn_list(window: AnyWindowHandle, cx: &mut TestAppContext) {
    let button = center("work", window, cx);
    click_at(window, button, cx);
    step(cx);
}

/// Opens a scene while the disk gives no answer, and opens the list when the scene is in it.
fn wait_long(scene: &str, desk: &Desk, window: AnyWindowHandle, cx: &mut TestAppContext) {
    write(&desk.path("silent"), "").unwrap();
    choose(scene, window, cx);
    wait_words("Background work, 1 running", cx);
    turn_list(window, cx);
    wait_words(&format!("Opening {scene}"), cx);
    wait_words("herd. Busy for ", cx);
}

fn press_button(button: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let place = look(window, cx, |window| {
        let has = |number: &u64| !window.find_all((button, *number)).is_empty();
        let number = (1..20).find(has)?;
        Some(window.find((button, number)).bounds().center())
    });
    click_at(window, place.flatten().unwrap(), cx);
}

#[gpui_kit::test]
fn a_scene_that_takes_long_stands_in_the_list_and_can_be_stopped(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "mistake.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("mistake.bsn", cx);
    wait_work("The game is built", cx);
    turn_list(window, cx);
    click("clear-work", cx);
    turn_list(window, cx);

    wait_long("island.bsn", &desk, window, cx);
    press_button("stop-work", window, cx);
    wait_words("You stopped opening island.bsn", cx);
    wait_without("3D view of island.bsn", cx);
    turn_list(window, cx);
    fs::remove_file(desk.path("silent")).unwrap();

    wait_long("island.bsn", &desk, window, cx);
    fs::remove_file(desk.path("silent")).unwrap();
    wait_words("island.bsn is open", cx);
    turn_list(window, cx);

    wait_long("mistake.bsn", &desk, window, cx);
    fs::remove_file(desk.path("silent")).unwrap();
    wait_words("mistake.bsn was not opened", cx);
    wait_words("herd, There is a mistake in line 3", cx);
    go_to("island.bsn", window, cx);
    wait_words("3D view of island.bsn", cx);
    press_button("work-way", window, cx);
    wait_words("3D view of mistake.bsn", cx);
}

/// What is done at once is no work that a person has to know.
#[gpui_kit::test]
fn a_scene_that_opens_at_once_leaves_no_line(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    turn_list(window, cx);
    let said = words(window, cx);
    assert!(!said.iter().any(|it| it.contains("island.bsn is open")));
}
