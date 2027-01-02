// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene that takes long to open, in the list of background work (DSK-10).

use super::kept::wait_without;
use super::playing::wait_until_it_can_run;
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

fn add_a_cube(window: AnyWindowHandle, cx: &mut TestAppContext) {
    press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
    wait_words("Empty thing", cx);
    for key in ["c", "u", "b", "enter"] {
        press(window, key, cx);
    }
}

/// The first cube needs a file in the game. The list of things is closed by then, so nothing else says that it takes long.
#[gpui_kit::test]
fn a_thing_that_waits_for_its_file_stands_in_the_list(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("island.bsn", cx);
    wait_work("The game is built", cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    turn_list(window, cx);
    click("clear-work", cx);
    turn_list(window, cx);
    write(&desk.path("silent"), "").unwrap();
    add_a_cube(window, cx);
    wait_words("Background work, 1 running", cx);
    turn_list(window, cx);
    wait_words("Changing island.bsn", cx);
    assert!(!words(window, cx).iter().any(|it| it == "Stop"));
    fs::remove_file(desk.path("silent")).unwrap();
    wait_words("island.bsn is changed", cx);
    wait_words("island.bsn, Not saved yet", cx);
    press(window, "escape", cx);

    // The file is there now, and the next one only needs the scene.
    add_a_cube(window, cx);
    wait_so("both cubes", cx, |cx| {
        press(window, keys("cmd-s", "ctrl-s"), cx);
        let text = fs::read_to_string(folder.join("assets/island.bsn")).unwrap();
        text.matches("#Cube").count() == 2
    });
}

/// The disk gives no answer for the file of the cube, so the game would start without it.
#[gpui_kit::test]
fn no_game_starts_while_a_new_thing_waits_for_its_file(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    wait_until_it_can_run(cx);
    write(&desk.path("silent"), "").unwrap();
    add_a_cube(window, cx);
    act(window, "wrensmith::RunGame", cx);
    wait_words("The game did not start", cx);
    wait_words("Your last change is still on its way into its scene", cx);
    fs::remove_file(desk.path("silent")).unwrap();
    wait_words("island.bsn, Not saved yet", cx);
    act(window, "wrensmith::RunGame", cx);
    wait_without("The game did not start", cx);
    wait_until_it_can_run(cx);
    let text = fs::read_to_string(folder.join("assets/island.bsn")).unwrap();
    assert_eq!(text.matches("#Cube").count(), 1);
}

/// A first cube needs a file too, and then closing waits for it.
#[gpui_kit::test]
fn closing_takes_a_thing_along_that_waits_for_its_file(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    write(&desk.path("silent"), "").unwrap();
    add_a_cube(window, cx);
    act(window, "panel::CloseTab", cx);
    wait_words("Without saving, what you added to island.bsn is lost.", cx);
    click("save-and-close", cx);
    wait_words(
        "Nothing closed, because the change is still on its way.",
        cx,
    );
    fs::remove_file(desk.path("silent")).unwrap();
    // The question says that it came, also when nobody presses anything.
    wait_id(("unsaved", 0_usize), cx);
    let said = words(window, cx).join(" ");
    assert!(!said.contains("what you added"), "{said}");
    save_and_close(cx);
    let text = fs::read_to_string(folder.join("assets/island.bsn")).unwrap();
    assert!(text.contains("shapes"), "{text}");
}

/// The sentence about what gets lost stands above the scenes, so nobody has to scroll to it.
#[gpui_kit::test]
fn what_gets_lost_is_in_sight_with_two_scenes_in_the_smallest_window(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "other.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    for scene in ["other.bsn", "island.bsn"] {
        choose(scene, window, cx);
        wait_for("the picture", cx, draws(scene));
        add_a_cube(window, cx);
        wait_words(&format!("{scene}, Not saved yet"), cx);
    }
    write(&desk.path("silent"), "").unwrap();
    add_a_cube(window, cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    act(window, "wrensmith::CloseProject", cx);
    wait_id(("unsaved", 1_usize), cx);
    wait_words("Without saving, what you added to island.bsn is lost.", cx);
    let found = look(window, cx, |window| {
        let sentence = window.find_all(("coming", 0_usize)).first()?.bounds();
        Some((sentence, window.find("save-and-close").bounds()))
    });
    let (sentence, buttons) = found.flatten().unwrap();
    let is_whole = sentence.top() >= px(0.) && sentence.bottom() <= buttons.top();
    assert!(is_whole, "{sentence:?} is not above {buttons:?}");
    fs::remove_file(desk.path("silent")).unwrap();
}

/// The card in the corner says it too, and waits. Else it covers the buttons that keep the work.
#[gpui_kit::test]
fn a_card_covers_no_button_of_the_question_about_unsaved_work(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    write(&desk.path("silent"), "").unwrap();
    add_a_cube(window, cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    act(window, "panel::CloseTab", cx);
    wait_words("Without saving, what you added to island.bsn is lost.", cx);
    // A file stands where a folder has to be.
    write(&folder.join("assets/models"), "").unwrap();
    fs::remove_file(desk.path("silent")).unwrap();
    click("save-and-close", cx);
    wait_for_the_disk("the reason", cx, |cx| {
        let says = "Choose Cancel to try it again. It is lost when this closes.";
        all_words(cx).iter().any(|it| it.ends_with(says))
    });
    for _ in 0..5 {
        step(cx);
    }
    let said = words(window, cx);
    assert!(!said.iter().any(|it| it == "Nothing was added"), "{said:?}");
    for id in ["close-without-saving", "stay", "save-and-close"] {
        let button = look(window, cx, |window| window.find(id).bounds()).unwrap();
        let is_whole = button.left() >= px(0.)
            && button.right() <= px(800.)
            && button.top() >= px(0.)
            && button.bottom() <= px(500.);
        assert!(is_whole, "{id} is at {button:?}");
    }
    click("stay", cx);
    wait_words("Nothing was added", cx);
}

/// What waits belongs to another scene, and that one stays open.
#[gpui_kit::test]
fn a_tab_closes_while_a_change_of_another_scene_waits(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "other.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    for scene in ["other.bsn", "island.bsn"] {
        choose(scene, window, cx);
        wait_for("the picture", cx, draws(scene));
    }
    write(&desk.path("silent"), "").unwrap();
    add_a_cube(window, cx);
    go_to("other.bsn", window, cx);
    wait_words("3D view of other.bsn", cx);
    act(window, "panel::CloseTab", cx);
    wait_so("the end of the tab", cx, |cx| {
        let asks = look(window, cx, |it| it.try_find("unsaved-question").is_some());
        assert_eq!(asks, Some(false), "nothing of it gets lost");
        !words(window, cx)
            .iter()
            .any(|it| it == "3D view of other.bsn")
    });
    fs::remove_file(desk.path("silent")).unwrap();
    wait_words("island.bsn, Not saved yet", cx);
}
