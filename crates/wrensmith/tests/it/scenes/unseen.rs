// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The line at the bottom of the inspector for a thing that nobody can see. The engine that stands in takes the reason from the name of
//! the scene.

use super::kept::wait_without;
use super::*;
use gpui_kit::{Bounds, OperatingSystem, Pixels};
use wrensmith::menus::Menus;

#[gpui_kit::test]
fn a_line_says_why_nobody_can_see_a_thing_and_repairs_it(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hidden.bsn"]);
    let file = folder.join("assets/hidden.bsn");
    let hidden = "#Hut bevy_camera::visibility::Visibility::Hidden\n";
    write(&file, hidden).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("hidden.bsn", window, cx);
    wait_for("the picture", cx, draws("hidden.bsn"));
    click("view", cx);
    let why = "You cannot see this, because it is hidden.";
    wait_words(why, cx);
    click("repair-unseen", cx);
    wait_without(why, cx);
    wait_words("hidden.bsn, Not saved yet", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without("hidden.bsn, Not saved yet", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), "#Hut\n");
    click("bar-undo", cx);
    wait_words("hidden.bsn, Not saved yet", cx);
    act(window, "scene::Save", cx);
    wait_without("hidden.bsn, Not saved yet", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), hidden);
}

/// What another scene says is not in this file, so there is nothing to take away.
#[gpui_kit::test]
fn a_thing_from_another_scene_shows_too(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["hidden.bsn"]);
    let file = folder.join("assets/hidden.bsn");
    write(&file, ":\"tree.bsn\" #Hut\n").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("hidden.bsn", window, cx);
    wait_for("the picture", cx, draws("hidden.bsn"));
    click("view", cx);
    click("repair-unseen", cx);
    wait_words("hidden.bsn, Not saved yet", cx);
    act(window, "scene::Save", cx);
    wait_without("hidden.bsn, Not saved yet", cx);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("Visibility::Inherited"), "{text}");
}

/// The line scrolls in the smallest window, and the keyboard brings each of its buttons into sight.
#[gpui_kit::test]
fn the_keyboard_reaches_both_buttons_with_large_text(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Menus::new(OperatingSystem::Linux)));
    let (desk, folder) = prepare(&["no_model.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("no_model.bsn", window, cx);
    wait_for("the picture", cx, draws("no_model.bsn"));
    click("view", cx);
    wait_id("another-file", cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    // There is room for one side.
    let inspector = serde_json::json!({ "tab": "inspector" });
    act_with(window, "panel::Open", inspector, cx);
    wait_id("another-file", cx);
    // Backwards, because Tab types in a text with more than one line.
    for id in ["repair-unseen", "another-file"] {
        let has_focus = |window: &Window| window.find(id).focused() == Some(true);
        for _ in 0..80 {
            if look(window, cx, has_focus) == Some(true) {
                break;
            }
            press(window, "shift-tab", cx);
        }
        assert_eq!(look(window, cx, has_focus), Some(true), "{id}");
        read(cx);
        let [panel, button] = ["view", id]
            .map(|id| look(window, cx, move |window| window.find(id).bounds()).unwrap());
        // Both panels end at the same height, and the line has the lower half.
        assert!(
            button.bottom() <= panel.bottom(),
            "{id}: {button:?} {panel:?}"
        );
        assert!(
            button.top() >= panel.center().y - px(1.),
            "{id}: {button:?} {panel:?}"
        );
    }
}

/// Both values are of one model, so they change together.
#[gpui_kit::test]
fn another_model_comes_in_place_of_a_missing_one(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["no_model.bsn"]);
    let file = folder.join("assets/no_model.bsn");
    let with = |model: &str| {
        format!(
            "#Hut bevy_mesh::components::Mesh3d(\"{model}#Mesh0/Primitive0\") \
             bevy_pbr::mesh_material::MeshMaterial3d<bevy_pbr::pbr_material::StandardMaterial>\
             (\"{model}#Material0\")\n"
        )
    };
    write(&file, &with("gone.glb")).unwrap();
    write(&folder.join("assets/trees/oak.glb"), "").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("no_model.bsn", window, cx);
    wait_for("the picture", cx, draws("no_model.bsn"));
    click("view", cx);
    click("another-file", cx);
    wait_words("trees/oak.glb", cx);
    press(window, "enter", cx);
    wait_words("no_model.bsn, Not saved yet", cx);
    act(window, "scene::Save", cx);
    wait_without("no_model.bsn, Not saved yet", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), with("trees/oak.glb"));
    click("bar-undo", cx);
    wait_words("no_model.bsn, Not saved yet", cx);
    act(window, "scene::Save", cx);
    wait_without("no_model.bsn, Not saved yet", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), with("gone.glb"));
}

/// Many things need no place, so the line is only for somebody who wants to move one.
#[gpui_kit::test]
fn a_thing_without_a_place_gets_one_when_somebody_wants_to_move_it(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["no_place.bsn"]);
    let file = folder.join("assets/no_place.bsn");
    write(&file, "#Rules\n").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("no_place.bsn", window, cx);
    wait_for("the picture", cx, draws("no_place.bsn"));
    click("view", cx);
    wait_id("parts", cx);
    let why = "You cannot move this, because it has no Transform.";
    assert!(!words(window, cx).iter().any(|it| it == why));
    act(window, "scene::MoveTool", cx);
    wait_words(why, cx);
    click("repair-unseen", cx);
    wait_without(why, cx);
    act(window, "scene::Save", cx);
    wait_without("no_place.bsn, Not saved yet", cx);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("transform::Transform"), "{text}");
    click("bar-undo", cx);
    wait_words("no_place.bsn, Not saved yet", cx);
    act(window, "scene::Save", cx);
    wait_without("no_place.bsn, Not saved yet", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), "#Rules\n");
}

#[gpui_kit::test]
fn a_size_a_shape_and_a_material_are_each_one_step_of_undo(cx: &mut TestAppContext) {
    let scenes = ["no_size.bsn", "no_shape.bsn", "no_material.bsn"];
    let (desk, folder) = prepare(&scenes);
    let flat = "#Hut bevy_transform::components::transform::Transform { \
                scale: glam::Vec3 { x: 0.0, y: 0.0, z: 0.0 } }\n";
    write(&folder.join("assets/no_size.bsn"), flat).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    for (scene, part) in scenes
        .into_iter()
        .zip(["x: 1.0", "Mesh3d", "MeshMaterial3d"])
    {
        let file = folder.join("assets").join(scene);
        let not_saved = format!("{scene}, Not saved yet");
        let before = fs::read_to_string(&file).unwrap();
        choose(scene, window, cx);
        wait_for("the picture", cx, draws(scene));
        click("view", cx);
        click("repair-unseen", cx);
        wait_words(&not_saved, cx);
        act(window, "scene::Save", cx);
        wait_without(&not_saved, cx);
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains(part), "{scene}: {text}");
        click("bar-undo", cx);
        wait_words(&not_saved, cx);
        act(window, "scene::Save", cx);
        wait_without(&not_saved, cx);
        assert_eq!(fs::read_to_string(&file).unwrap(), before, "{scene}");
    }
}

/// The fields stand where they stood. The line itself comes and goes.
fn stay(before: &[(String, Bounds<Pixels>)], after: &[(String, Bounds<Pixels>)]) {
    for field in ["Position X", "Rotation X", "Scale X", "Rooms", "Sign"] {
        let place = |all: &[(String, Bounds<Pixels>)]| {
            let field = all.iter().find(|(name, _)| name == field);
            field.map(|(_, place)| *place)
        };
        let before = place(before);
        assert!(before.is_some(), "{field}");
        assert_eq!(place(after), before, "{field}");
    }
}

#[gpui_kit::test]
fn the_line_moves_no_value(cx: &mut TestAppContext) {
    let (_desk, _, window) = inspector::open("valued_no_place.bsn", cx);
    let why = "You cannot move this, because it has no Transform.";
    // The second window has no room for all values.
    for height in [900., 500.] {
        cx.simulate_window_resize(window, size(px(1440.), px(height)));
        step(cx);
        let end = |cx: &mut TestAppContext| {
            let at = look(window, cx, |window| window.find("parts").bounds().center()).unwrap();
            let delta = ScrollDelta::Pixels(point(px(0.), px(-5000.)));
            let mut person = VisualTestContext::from_window(window, cx);
            person.simulate_event(ScrollEvent {
                position: at,
                delta,
                ..ScrollEvent::default()
            });
            step(cx);
        };
        // At the first value, at the end without the line, and at the end with it.
        for [before, after] in [[false, false], [true, false], [false, true]] {
            let top = inspector::places(window, cx);
            if before {
                end(cx);
            }
            let places = inspector::places(window, cx);
            assert!(!before || height > 600. || places != top, "it scrolled");
            act(window, "scene::MoveTool", cx);
            wait_words(why, cx);
            step(cx);
            stay(&places, &inspector::places(window, cx));
            if after {
                end(cx);
            }
            let places = inspector::places(window, cx);
            act(window, "scene::SelectTool", cx);
            wait_without(why, cx);
            step(cx);
            stay(&places, &inspector::places(window, cx));
        }
    }
}

/// The eye in the tree is no edit, and neither is the button.
#[gpui_kit::test]
fn a_thing_that_the_eye_hides_shows_again(cx: &mut TestAppContext) {
    let (_desk, _, window) = inspector::open("valued.bsn", cx);
    let why = "This is hidden here. Players still see it.";
    press(window, "h", cx);
    wait_words(why, cx);
    click("repair-unseen", cx);
    wait_without(why, cx);
    assert!(
        !words(window, cx)
            .iter()
            .any(|it| it.contains("Not saved yet"))
    );
}

/// The shape needs a file first, and nothing else is unsaved then.
#[gpui_kit::test]
fn closing_waits_for_a_shape_that_the_line_gives(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["no_shape.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("no_shape.bsn", window, cx);
    wait_for("the picture", cx, draws("no_shape.bsn"));
    click("view", cx);
    wait_id("repair-unseen", cx);
    write(&desk.path("silent"), "").unwrap();
    click("repair-unseen", cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_words(
        "Without saving, your last change in no_shape.bsn is lost.",
        cx,
    );
    fs::remove_file(desk.path("silent")).unwrap();
    save_and_close(cx);
    let text = fs::read_to_string(folder.join("assets/no_shape.bsn")).unwrap();
    assert!(text.contains("Mesh3d"), "{text}");
}
