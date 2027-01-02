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

/// The engine that stands in selects the first thing with each click, and that is a camera here.
#[gpui_kit::test]
fn the_selected_camera_has_its_small_picture_until_a_person_hides_it(cx: &mut TestAppContext) {
    for (scene, label) in [
        ("camera.bsn", "What the camera sees"),
        (
            "cameras_off.bsn",
            "What the camera sees. This camera is off when the game starts.",
        ),
        (
            "cameras_top.bsn",
            "What this camera alone sees. The game draws it over Map camera.",
        ),
        (
            "cameras_low.bsn",
            "What this camera alone sees. The game draws Map camera over it.",
        ),
        (
            "cameras_part.bsn",
            "What the camera sees. It draws in a part of the window.",
        ),
        (
            "cameras_image.bsn",
            "What the camera sees. It draws into an image or another window.",
        ),
    ] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        let (desk, _, window) = open_in(scene, cx);
        // What the engine heard last about its place.
        let has_place = || {
            let all = fs::read_to_string(desk.path("programs/camera_sizes")).unwrap_or_default();
            all.lines().last().is_some_and(|last| last != "None")
        };
        wait_without(label, cx);
        assert!(!has_place());
        click("view", cx);
        wait_words(label, cx);
        wait_so("its place", cx, |_| has_place());
        act(window, "scene::ToggleCameraPicture", cx);
        wait_without(label, cx);
        wait_so("no place", cx, |_| !has_place());
        act(window, "scene::ToggleCameraPicture", cx);
        wait_words(label, cx);
        // The window gets so small that the picture would cover the scene.
        VisualTestContext::from_window(window, cx).simulate_resize(size(px(900.), px(500.)));
        wait_without(label, cx);
        wait_so("no place again", cx, |_| !has_place());
        // Only a warning about the cameras matters more.
        let why = "Make the 3D view larger to see what this camera sees.";
        if scene == "camera.bsn" {
            wait_words(why, cx);
            act(window, "scene::ToggleCameraPicture", cx);
            wait_without(why, cx);
            act(window, "scene::ToggleCameraPicture", cx);
            wait_words(why, cx);
            VisualTestContext::from_window(window, cx).simulate_resize(size(px(1600.), px(1000.)));
            wait_words(label, cx);
            wait_without(why, cx);
        } else if scene == "cameras_off.bsn" {
            wait_without(why, cx);
        }
    }
}

#[gpui_kit::test]
fn a_shape_has_no_small_picture(cx: &mut TestAppContext) {
    let (_desk, _, _window) = open_in("island.bsn", cx);
    click("view", cx);
    wait_id("parts", cx);
    wait_without("What the camera sees", cx);
}

const THROUGH: &str = "You look through Game camera. When you move the view, the camera moves too.";

/// Waits until the view looks through the camera, or not.
fn wait_through(is_through: bool, cx: &mut TestAppContext) {
    if is_through {
        wait_words(THROUGH, cx);
        wait_id("through-frame", cx);
        wait_without("What the camera sees", cx);
    } else {
        wait_without(THROUGH, cx);
        wait_words("What the camera sees", cx);
    }
}

#[gpui_kit::test]
fn a_move_of_the_view_moves_the_camera_as_one_step(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("camera.bsn", cx);
    let before = save(&file, window, cx);
    click("view", cx);
    wait_through(false, cx);
    click("look-through", cx);
    wait_through(true, cx);
    wait_without(NOT_SAVED, cx);
    act(window, "scene::TurnCameraLeft", cx);
    wait_words(NOT_SAVED, cx);
    let text = save(&file, window, cx);
    assert!(text.contains("x: 3.0, y: 2.0, z: 4.0"), "{text}");
    wait_through(true, cx);
    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), before, "one step");
}

/// Nothing of it is written, and the small picture is there again.
#[gpui_kit::test]
fn every_way_leads_back_to_the_own_view(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("camera.bsn", cx);
    let before = save(&file, window, cx);
    click("view", cx);
    wait_through(false, cx);
    let ways: [&dyn Fn(&mut TestAppContext); 5] = [
        &|cx| {
            click("my-view", cx);
        },
        &|cx| press(window, "escape", cx),
        &|cx| act(window, "scene::BackToMyView", cx),
        &|cx| press(window, "f", cx),
        &|cx| press(window, "7", cx),
    ];
    for leave in ways {
        act(window, "scene::LookThroughCamera", cx);
        wait_through(true, cx);
        leave(cx);
        wait_through(false, cx);
    }
    wait_without(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), before);
}

#[gpui_kit::test]
fn a_locked_camera_says_that_the_view_does_not_move(cx: &mut TestAppContext) {
    let (_desk, _, window) = open_in("camera.bsn", cx);
    click("view", cx);
    wait_through(false, cx);
    act(window, "scene::LookThroughCamera", cx);
    wait_through(true, cx);
    press(window, "l", cx);
    wait_words(
        "You look through Game camera. It is locked, so the view does not move.",
        cx,
    );
    press(window, "l", cx);
    wait_through(true, cx);
}

/// The line has only the name there, and a screen reader still hears all of it.
#[gpui_kit::test]
fn the_way_back_is_in_sight_in_the_smallest_window_with_large_text(cx: &mut TestAppContext) {
    let (desk, _, window) = open_in("camera.bsn", cx);
    click("view", cx);
    wait_through(false, cx);
    act(window, "scene::LookThroughCamera", cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    wait_through(true, cx);
    let (line, button, view) = look(window, cx, |window| {
        let at = |id: &'static str| window.find(id).bounds();
        (at("through"), at("my-view"), at("view"))
    })
    .unwrap();
    assert!(button.right() <= view.right() && button.left() >= view.left());
    assert!(
        line.size.height <= view.size.height / 3.,
        "{line:?} in {view:?}"
    );
    click("my-view", cx);
    wait_without(THROUGH, cx);
}

/// A wheel gives many lines, and the file has the last place.
#[gpui_kit::test]
fn every_move_in_a_row_is_written(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_in("camera.bsn", cx);
    let before = save(&file, window, cx);
    click("view", cx);
    wait_through(false, cx);
    act(window, "scene::LookThroughCamera", cx);
    wait_through(true, cx);
    for _ in 0..5 {
        act(window, "scene::TurnCameraLeft", cx);
    }
    // The engine tells this after the moves. The clock stands still until then, because only quick moves are one step.
    act(window, "scene::BackToMyView", cx);
    wait_for_the_disk("the own view", cx, |cx| {
        !words(window, cx).iter().any(|it| it.contains(THROUGH))
    });
    wait_through(false, cx);
    wait_words(NOT_SAVED, cx);
    let text = save(&file, window, cx);
    assert!(text.contains("z: 8.0"), "{text}");
    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(save(&file, window, cx), before, "one step");
}

/// The engine says the last place only when another scene is in front.
#[gpui_kit::test]
fn the_last_move_before_another_tab_is_written(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["camera_late.bsn", "island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    cx.simulate_window_resize(window, size(px(3000.), px(900.)));
    choose("camera_late.bsn", window, cx);
    wait_for("the picture", cx, draws("camera_late.bsn"));
    click("view", cx);
    wait_through(false, cx);
    act(window, "scene::LookThroughCamera", cx);
    wait_through(true, cx);
    act(window, "scene::TurnCameraLeft", cx);
    read(cx);
    wait_without(NOT_SAVED, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    wait_words(NOT_SAVED, cx);
    choose("camera_late.bsn, Not saved yet", window, cx);
    wait_for("the picture", cx, draws("camera_late.bsn"));
    let text = save(&folder.join("assets/camera_late.bsn"), window, cx);
    assert!(text.contains("x: 3.0, y: 2.0, z: 4.0"), "{text}");
    wait_through(false, cx);
}

#[gpui_kit::test]
fn a_new_engine_shows_the_own_view_and_the_camera_stays_where_it_was_put(cx: &mut TestAppContext) {
    let (desk, file, window) = open_in("camera.bsn", cx);
    click("view", cx);
    wait_through(false, cx);
    act(window, "scene::LookThroughCamera", cx);
    wait_through(true, cx);
    act(window, "scene::TurnCameraLeft", cx);
    wait_words(NOT_SAVED, cx);
    starts(&desk).last().unwrap().end();
    wait_so("another engine", cx, |_| starts(&desk).len() == 2);
    wait_for("the picture", cx, draws("camera.bsn"));
    wait_through(false, cx);
    let text = save(&file, window, cx);
    assert!(text.contains("z: 4.0"), "{text}");
}

/// The line about the file is above it, and has its own buttons.
#[gpui_kit::test]
fn the_way_back_is_in_sight_below_another_line(cx: &mut TestAppContext) {
    let (desk, file, window) = open_in("camera.bsn", cx);
    click("view", cx);
    wait_through(false, cx);
    act(window, "scene::LookThroughCamera", cx);
    wait_through(true, cx);
    fs::remove_file(&file).unwrap();
    wait_id("file-gone", cx);
    for percent in [100, 200] {
        size_text(percent, &desk, window, cx);
        cx.simulate_window_resize(window, size(px(800.), px(500.)));
        read(cx);
        let at = |id, cx: &mut TestAppContext| {
            look(window, cx, |window| window.find(id).bounds()).unwrap()
        };
        let (line, button, view) = (at("file-gone", cx), at("my-view", cx), at("view", cx));
        assert!(line.top() >= view.top(), "{line:?} {view:?}");
        assert!(line.bottom() <= button.top(), "{line:?} {button:?}");
        assert!(button.bottom() <= view.bottom(), "{button:?} {view:?}");
        wait_words(THROUGH, cx);
    }
    click("my-view", cx);
    wait_without(THROUGH, cx);
}

/// The whole sentences would cover the tools there. A screen reader hears them.
#[gpui_kit::test]
fn a_warning_about_the_cameras_is_short_in_a_small_window(cx: &mut TestAppContext) {
    for (scene, whole) in [
        (
            "cameras_off.bsn",
            "No camera of this scene is on. Switch one on, unless your code brings one.",
        ),
        (
            "cameras_over.bsn",
            "both on and have the same Order, so one draws over the other.",
        ),
    ] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        let (desk, _, window) = open_in(scene, cx);
        wait_words(whole, cx);
        size_text(200, &desk, window, cx);
        cx.simulate_window_resize(window, size(px(800.), px(500.)));
        wait_id("short-words", cx);
        wait_words(whole, cx);
        let at = |id, cx: &mut TestAppContext| {
            look(window, cx, |window| window.find(id).bounds()).unwrap()
        };
        let (line, view) = (at("about-cameras", cx), at("view", cx));
        assert!(
            line.size.height <= view.size.height / 3.,
            "{line:?} in {view:?}"
        );
    }
}

/// The first move still goes on, so the scene has no edit, and nobody would be asked about it.
#[gpui_kit::test]
fn a_move_that_goes_on_is_no_lost_work_when_everything_closes(cx: &mut TestAppContext) {
    for close in [
        "panel::CloseTab",
        "wrensmith::CloseProject",
        "wrensmith::Quit",
    ] {
        let mut cx = cx.new_app();
        let cx = &mut cx;
        let (_desk, _, window) = open_in("camera_late.bsn", cx);
        click("view", cx);
        wait_through(false, cx);
        act(window, "scene::LookThroughCamera", cx);
        wait_through(true, cx);
        act(window, "scene::TurnCameraLeft", cx);
        read(cx);
        wait_without(NOT_SAVED, cx);
        act(window, close, cx);
        wait_id("close-without-saving", cx);
    }
}
