// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Values that are another thing of the scene. A click for one of them is on the third thing.

use std::fs;

use gpui_kit::TestAppContext;

use super::*;

const SCENE: &str = "#Inn
village::Follows { leader: #Oak }
--
#Oak village::Tree
--
bevy_ecs::name::Name(\"Old fox\") village::Fox
";

const POINT: &str = "Leader, point at it in the 3D view";
const SAYS: &str = "Click the thing for “Leader”. Escape ends it.";

/// What the file has after the third thing became a value.
fn with_fox(value: &str) -> String {
    let text = SCENE.replace("leader: #Oak", value);
    text.replace(
        "bevy_ecs::name::Name(\"Old",
        "#Oldfox bevy_ecs::name::Name(\"Old",
    )
}

fn saves(expected: &str, file: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_words(&not_saved(file), cx);
    assert_eq!(save(file, window, cx), expected);
}

fn undoes(file: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) {
    click("bar-undo", cx);
    saves(SCENE, file, window, cx);
}

#[gpui_kit::test]
fn another_thing_comes_from_the_list(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("follows.bsn", SCENE, cx);
    wait_words("Leader", cx);
    wait_so("the name of the value", cx, |cx| {
        value("Leader", window, cx) == "Oak"
    });
    click_field("Leader", window, cx);
    for letter in ["f", "o", "x"] {
        press(window, letter, cx);
    }
    press(window, "enter", cx);
    saves(&with_fox("leader: #Oldfox"), &file, window, cx);
    undoes(&file, window, cx);

    // A value that can be missing.
    click_field("Rival", window, cx);
    for letter in ["o", "a", "k"] {
        press(window, letter, cx);
    }
    press(window, "enter", cx);
    let both = SCENE.replace("leader: #Oak", "leader: #Oak, rival: Some(#Oak)");
    saves(&both, &file, window, cx);
}

#[gpui_kit::test]
fn a_click_in_the_view_answers_the_field(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("follows.bsn", SCENE, cx);
    wait_words("Leader", cx);
    wait_words("Tools", cx);
    let place = |name: &str, cx: &mut TestAppContext| {
        look(window, cx, |window| window.find_by_label(name).bounds()).unwrap()
    };
    let (field, view) = ("Leader", "3D view of follows.bsn");
    let before = [field, view].map(|name| place(name, cx));
    click_field(POINT, window, cx);
    wait_words(SAYS, cx);
    wait_without("Tools", cx);
    assert_eq!([field, view].map(|name| place(name, cx)), before);
    click("view", cx);
    saves(&with_fox("leader: #Oldfox"), &file, window, cx);
    wait_without(SAYS, cx);
    wait_words("Tools", cx);
    assert!(
        words(window, cx).iter().any(|it| it == POINT),
        "the same thing is selected"
    );
}

/// Nothing changes, and the next click selects again.
#[gpui_kit::test]
fn a_person_can_end_the_click(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("follows.bsn", SCENE, cx);
    wait_words("Leader", cx);
    for end in ["the field", "escape", "escape in a text", "the line"] {
        if end == "escape in a text" {
            click_field("Name of the thing", window, cx);
        }
        click_field(POINT, window, cx);
        wait_words(SAYS, cx);
        match end {
            "the field" => click_field(POINT, window, cx),
            "escape" | "escape in a text" => press(window, "escape", cx),
            _ => drop(click("stop-pointing", cx)),
        }
        wait_without(SAYS, cx);
    }
    click("view", cx);
    step(cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), SCENE);
    assert!(!all_words(cx).contains(&not_saved(&file)));
}

#[gpui_kit::test]
fn another_scene_in_the_view_ends_the_click(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["follows.bsn", "other.bsn"]);
    let file = folder.join("assets/follows.bsn");
    write(&file, SCENE).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("follows.bsn", window, cx);
    wait_for("the picture", cx, draws("follows.bsn"));
    click("view", cx);
    wait_words("Leader", cx);
    click_field(POINT, window, cx);
    wait_words(SAYS, cx);
    choose("other.bsn", window, cx);
    wait_for("the picture", cx, draws("other.bsn"));
    wait_without(SAYS, cx);
    choose("follows.bsn", window, cx);
    wait_for("the picture", cx, draws("follows.bsn"));
    wait_words("Leader", cx);
    wait_without(SAYS, cx);
    click("view", cx);
    step(cx);
    assert!(!all_words(cx).contains(&not_saved(&file)));
}

/// The line over the view goes with the scene, or with its engine.
#[gpui_kit::test]
fn a_closed_tab_ends_the_click(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with("follows.bsn", SCENE, cx);
    click_field(POINT, window, cx);
    wait_words(SAYS, cx);
    act(window, "panel::CloseTab", cx);
    wait_without(SAYS, cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), SCENE);
}

#[gpui_kit::test]
fn the_end_of_the_engine_ends_the_click(cx: &mut TestAppContext) {
    let (desk, file, window) = open_with("follows.bsn", SCENE, cx);
    click_field(POINT, window, cx);
    wait_words(SAYS, cx);
    File::create(desk.path("programs/dies")).unwrap();
    starts(&desk).last().unwrap().end();
    wait_id("no-engine", cx);
    wait_without(SAYS, cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), SCENE);
}
