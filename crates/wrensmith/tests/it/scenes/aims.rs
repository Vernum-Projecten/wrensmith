// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a person does with the cameras and the lights of a scene. The engine that stands in says by the name of the
//! scene what its first thing is.

use super::kept::wait_without;
use super::tools::open_in;
use super::*;

const NOT_SAVED: &str = "Not saved yet";

fn save(file: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) -> String {
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without(NOT_SAVED, cx);
    fs::read_to_string(file).unwrap()
}

/// The view stands at 3, 2, 4, and a light without a `Transform` gets one too.
#[gpui_kit::test]
fn a_camera_and_a_light_go_to_where_the_person_looks_as_one_step(cx: &mut TestAppContext) {
    for (scene, action, other) in [
        (
            "camera.bsn",
            "scene::PutCameraWhereILook",
            "scene::PutLightWhereILook",
        ),
        (
            "light.bsn",
            "scene::PutLightWhereILook",
            "scene::PutCameraWhereILook",
        ),
    ] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        let (_desk, file, window) = open_in(scene, cx);
        let before = save(&file, window, cx);
        click("view", cx);
        wait_id("parts", cx);
        // It is no light, and it is no camera.
        act(window, other, cx);
        act(window, action, cx);
        wait_words(NOT_SAVED, cx);
        let text = save(&file, window, cx);
        assert!(text.contains("x: 3.0, y: 2.0, z: 4.0"), "{text}");
        assert!(text.contains("rotation"), "{text}");
        click("bar-undo", cx);
        wait_words(NOT_SAVED, cx);
        assert_eq!(save(&file, window, cx), before, "one step");
    }
}

#[gpui_kit::test]
fn a_shape_does_not_go_there(cx: &mut TestAppContext) {
    let (_desk, _, window) = open_in("island.bsn", cx);
    click("view", cx);
    wait_id("parts", cx);
    act(window, "scene::PutCameraWhereILook", cx);
    for _ in 0..10 {
        step(cx);
    }
    wait_without(NOT_SAVED, cx);
}

#[gpui_kit::test]
fn a_locked_camera_stays_where_it_is_and_says_why(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("camera.bsn", cx);
    let before = save(&file, window, cx);
    click("view", cx);
    wait_id("parts", cx);
    press(window, "l", cx);
    act(window, "scene::PutCameraWhereILook", cx);
    wait_words(
        "Something that is selected is locked here. Unlock it first.",
        cx,
    );
    assert_eq!(save(&file, window, cx), before);
}

#[gpui_kit::test]
fn the_tree_marks_the_camera_that_the_game_starts_with(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["camera.bsn", "cameras_over.bsn", "cameras_off.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    let turn_to_the_tree_or_back = |cx: &mut TestAppContext| {
        let tree = serde_json::json!({ "panel": "scene" });
        act_with(window, "panel::Toggle", tree, cx);
    };
    let flagged = "Hut, the game starts with it";
    let over = "Game camera and Map camera are both on and have the same Order, so one draws over the other. \
                Give one of them another Order, or switch it off.";
    let off = "No camera of this scene is on. Switch one on, unless your code brings one.";
    for (scene, is_flagged, says) in [
        ("cameras_over.bsn", false, Some(over)),
        ("camera.bsn", true, None),
        ("cameras_off.bsn", false, Some(off)),
    ] {
        choose(scene, window, cx);
        wait_for("the picture", cx, draws(scene));
        turn_to_the_tree_or_back(cx);
        wait_words(if is_flagged { flagged } else { "Hut" }, cx);
        if let Some(says) = says {
            wait_words(says, cx);
        }
        for other in [over, off].into_iter().filter(|it| Some(*it) != says) {
            wait_without(other, cx);
        }
        let flags = look(window, cx, |window| window.find_all("first-camera").len());
        assert_eq!(flags, Some(usize::from(is_flagged)), "{scene}");
        turn_to_the_tree_or_back(cx);
    }
}
