// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Rotations as the four numbers of Bevy, and sums in the fields for numbers.

use std::fs;

use gpui_kit::TestAppContext;

use super::remove::right_click;
use super::*;

const FOUR: &str = "Show the four numbers of Bevy";

/// Chooses the first entry in the menu of "Transform".
fn change_unit(window: AnyWindowHandle, cx: &mut TestAppContext) {
    right_click("Transform", window, cx);
    wait_words(FOUR, cx);
    press(window, "down", cx);
    press(window, "enter", cx);
    wait_without(FOUR, cx);
}

/// A test sends nothing else with Enter, so each step has its own text in the file.
#[gpui_kit::test]
fn a_rotation_shows_its_four_numbers(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let before = fs::read_to_string(&file).unwrap();
    change_unit(window, cx);
    wait_words("Rotation W", cx);
    assert_eq!(value("Rotation W", window, cx), "1");
    assert_eq!(value("Rotation X", window, cx), "0");
    type_in("Rotation Y", "1", window, cx);
    press(window, "enter", cx);
    holds_one_step(
        &file,
        &before,
        "y: 0.70710677, z: 0.0, w: 0.70710677",
        window,
        cx,
    );

    type_in("Rotation W", "0", window, cx);
    press(window, "enter", cx);
    wait_words(
        "Four times 0 is no rotation. One of them has to be another number.",
        cx,
    );
    press(window, "escape", cx);
    change_unit(window, cx);
    wait_without("Rotation W", cx);
    assert_eq!(value("Rotation Y", window, cx), "0");
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
}

/// Only all four together are a rotation. One at a time, each of them would change the other three.
#[gpui_kit::test]
fn the_four_numbers_go_together_when_the_last_one_is_left(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let before = fs::read_to_string(&file).unwrap();
    change_unit(window, cx);
    wait_words("Rotation W", cx);
    click_field("Rotation X", window, cx);
    for at in 0..4 {
        press(window, keys("cmd-a", "ctrl-a"), cx);
        cx.update_window(window, |_, window, cx| window.input("0.5", cx))
            .unwrap();
        press(window, "tab", cx);
        let typed = ["X", "Y", "Z", "W"].map(|name| value(&format!("Rotation {name}"), window, cx));
        let expected = [0, 1, 2, 3].map(|it| match it {
            it if it <= at => "0.5",
            3 => "1",
            _ => "0",
        });
        assert_eq!(typed[..3], expected[..3], "after {at}");
    }
    holds_one_step(&file, &before, "x: 0.5, y: 0.5, z: 0.5, w: 0.5", window, cx);

    // Nothing is new in the field that is left, and the one before it still goes.
    type_in("Rotation Z", "1", window, cx);
    press(window, "tab", cx);
    press(window, "tab", cx);
    holds_one_step(&file, &before, "z: 0.70710677, w: 0.70710677", window, cx);

    // A save takes them along while the focus is still in one of them.
    type_in("Rotation X", "1", window, cx);
    press(window, "tab", cx);
    let text = save(&file, window, cx);
    assert!(text.contains("x: 0.70710677"), "{text}");
}

#[gpui_kit::test]
fn a_number_past_its_limit_says_so(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let before = fs::read_to_string(&file).unwrap();
    type_in("Rooms", "300", window, cx);
    press(window, "enter", cx);
    wait_words("At most 255.", cx);
    holds_one_step(&file, &before, "rooms: 255", window, cx);
    type_in("Rooms", "4", window, cx);
    press(window, "enter", cx);
    wait_without("At most 255.", cx);
}

/// What stands in the field belongs to the unit beside it.
#[gpui_kit::test]
fn another_unit_sends_what_somebody_typed(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let before = fs::read_to_string(&file).unwrap();
    type_in("Rotation Y", "180/2", window, cx);
    change_unit(window, cx);
    wait_words("Rotation W", cx);
    holds_one_step(&file, &before, "y: 0.70710677", window, cx);
}

#[gpui_kit::test]
fn a_sum_becomes_its_result(cx: &mut TestAppContext) {
    let (_desk, file, window) = open("valued.bsn", cx);
    let before = fs::read_to_string(&file).unwrap();
    for (field, typed, part) in [
        ("Position X", "(1,5 + 2) * 2", "x: 7.0"),
        ("Rooms", "20/5", "rooms: 4"),
    ] {
        type_in(field, typed, window, cx);
        press(window, "enter", cx);
        holds_one_step(&file, &before, part, window, cx);
    }
    type_in("Rooms", "5/2", window, cx);
    press(window, "enter", cx);
    wait_words("This has to be a whole number, such as 3.", cx);
}

/// 90 degrees around Y.
const TURNED: &str = "#Inn
bevy_transform::components::transform::Transform { rotation: glam::Quat { x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 } }
";

/// Types in Y, goes on to W with the keyboard, and types there.
fn type_y_and_w(y: &str, w: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    type_in("Rotation Y", y, window, cx);
    for _ in 0..2 {
        press(window, "tab", cx);
    }
    press(window, keys("cmd-a", "ctrl-a"), cx);
    cx.update_window(window, |_, window, cx| window.input(w, cx))
        .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_start_of_the_game_takes_all_four_numbers_along(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("turned.bsn", TURNED, cx);
    change_unit(window, cx);
    wait_words("Rotation W", cx);
    wait_until_it_can_run(cx);
    type_y_and_w("0", "0", window, cx);
    act(window, "wrensmith::RunGame", cx);
    wait_words("The game did not start", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), TURNED);
    type_y_and_w("-1", "1", window, cx);
    act(window, "wrensmith::RunGame", cx);
    wait_in_file("y: -0.70710677, z: 0.0, w: 0.70710677", &file, cx);
}

/// Two of the four are typed, and only the text that is no number is named.
#[gpui_kit::test]
fn only_what_is_no_number_is_named(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("turned.bsn", TURNED, cx);
    change_unit(window, cx);
    wait_words("Rotation W", cx);
    wait_until_it_can_run(cx);
    type_in("Rotation X", "abc", window, cx);
    for _ in 0..2 {
        press(window, "tab", cx);
    }
    press(window, keys("cmd-a", "ctrl-a"), cx);
    cx.update_window(window, |_, window, cx| window.input("0.5", cx))
        .unwrap();
    cx.run_until_parked();
    act(window, "wrensmith::RunGame", cx);
    let why = |text: &str, letter: &str| {
        format!("“{text}” for Rotation {letter} is no value. Change it, and run the game again.")
    };
    wait_words(&why("abc", "X"), cx);
    wait_words("This has to be a number, such as 1.5.", cx);
    assert!(!all_words(cx).contains(&why("0.5", "Z")));
    act(window, "wrensmith::CloseProject", cx);
    wait_id("unsaved-question", cx);
    let named = |text: &str, cx: &mut TestAppContext| {
        all_words(cx)
            .iter()
            .any(|it| it.contains(&format!("“{text}” for Rotation")))
    };
    assert!(named("abc", cx), "{:?}", all_words(cx));
    assert!(!named("0.5", cx), "{:?}", all_words(cx));
    assert_eq!(fs::read_to_string(&file).unwrap(), TURNED);
}

/// Each way to be done with them takes all four, or puts all four back.
#[gpui_kit::test]
fn the_four_numbers_of_a_turned_thing_stay_together(cx: &mut TestAppContext) {
    const NO_TURN: &str = "Four times 0 is no rotation. One of them has to be another number.";
    let (_desk, file, window) = open_with("turned.bsn", TURNED, cx);
    change_unit(window, cx);
    wait_words("Rotation W", cx);
    let all = |cx: &mut TestAppContext| {
        ["X", "Y", "Z", "W"].map(|name| value(&format!("Rotation {name}"), window, cx))
    };
    let before = all(cx);
    assert_eq!(before, ["0", "0.70710677", "0", "0.70710677"]);
    let leave = |cx: &mut TestAppContext| {
        click_field("Name of the thing", window, cx);
        step(cx);
    };
    for end in ["enter", "save", "escape", "leave"] {
        type_y_and_w("1", "1", window, cx);
        match end {
            "save" => act(window, "scene::Save", cx),
            "leave" => leave(cx),
            key => press(window, key, cx),
        }
        if end != "save" {
            assert_eq!(all(cx), before, "{end}");
        }
        leave(cx);
        assert_eq!(save(&file, window, cx), TURNED, "{end}");
    }
    for end in ["enter", "leave"] {
        type_y_and_w("0", "0", window, cx);
        match end {
            "leave" => leave(cx),
            key => press(window, key, cx),
        }
        wait_words(NO_TURN, cx);
        assert_eq!(all(cx), before, "{end}");
        leave(cx);
        assert_eq!(save(&file, window, cx), TURNED, "{end}");
    }
    // One text that is no number says why, and the right number beside it goes back with it.
    type_y_and_w("abc", "1", window, cx);
    press(window, "enter", cx);
    wait_words("This has to be a number, such as 1.5.", cx);
    assert_eq!(all(cx), before);
    leave(cx);
    assert_eq!(save(&file, window, cx), TURNED);
}
