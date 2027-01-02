// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Adding something to the scene in the view.

use super::kept::wait_without;
use super::*;

fn open_add(window: AnyWindowHandle, cx: &mut TestAppContext) {
    press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
}

#[gpui_kit::test]
fn a_cube_comes_where_the_person_looks_and_goes_with_undo(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn"]);
    let scene = folder.join("assets/herd.bsn");
    let text = || fs::read_to_string(&scene).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("herd.bsn", window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    open_add(window, cx);
    wait_words("Spotlight", cx);
    for key in ["c", "u", "b", "enter"] {
        press(window, key, cx);
    }
    wait_words("herd.bsn, Not saved yet", cx);
    wait_so("the selection", cx, |_| {
        fs::read_to_string(desk.path("programs/selected")).is_ok_and(|it| it.contains("Things"))
    });
    assert!(folder.join("assets/models/shapes.gltf").is_file());
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without("Not saved yet", cx);
    assert!(text().contains("#Cube") && text().contains("x: 3.0, y: 0.5, z: 0.0"));
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words("herd.bsn, Not saved yet", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without("Not saved yet", cx);
    assert_eq!(text(), HUT);
}

/// The view takes its time, and the person presses again meanwhile.
#[gpui_kit::test]
fn two_presses_open_one_list(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["ponders.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("ponders.bsn", window, cx);
    wait_for("the picture", cx, draws("ponders.bsn"));
    for _ in 0..2 {
        press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    }
    write(&desk.path("programs/goes-on"), "").unwrap();
    wait_id("add", cx);
    press(window, "escape", cx);
    wait_so("the end of the list", cx, |cx| {
        look(window, cx, |window| window.find_all("add").is_empty()) == Some(true)
    });
    // It opens again afterwards.
    open_add(window, cx);
}

#[gpui_kit::test]
fn a_flat_scene_gets_nothing_with_depth(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["flat.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("flat.bsn", window, cx);
    wait_for("the picture", cx, draws("flat.bsn"));
    open_add(window, cx);
    wait_words("and this one is in 2D", cx);
    press(window, "enter", cx);
    press(window, "escape", cx);
    assert!(!folder.join("assets/models").exists());
}

/// An empty scene offers it in the middle of its tab.
#[gpui_kit::test]
fn a_model_and_a_scene_of_the_project_come_into_an_empty_scene(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["empty.bsn", "levels/tree.bsn"]);
    write(&folder.join("assets/empty.bsn"), "").unwrap();
    write(&folder.join("assets/models/rock.glb"), "").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("empty.bsn", window, cx);
    click("add-first", cx);
    wait_id("add", cx);
    for key in ["r", "o", "c", "k"] {
        press(window, key, cx);
    }
    wait_words("models/rock.glb", cx);
    // The files can come after the word that looks for them.
    let row = chosen(Role::ListBoxOption, window, cx);
    assert!(row.is_some_and(|(name, _)| name == "models/rock.glb"));
    press(window, "enter", cx);
    wait_words("empty.bsn, Not saved yet", cx);
    wait_without("This scene is empty", cx);
    open_add(window, cx);
    for key in ["t", "r", "e", "e"] {
        press(window, key, cx);
    }
    wait_words("levels/tree.bsn", cx);
    press(window, "enter", cx);
    wait_so("both in the file", cx, |cx| {
        press(window, keys("cmd-s", "ctrl-s"), cx);
        let text = fs::read_to_string(folder.join("assets/empty.bsn")).unwrap();
        text.contains("models/rock.glb#Scene0") && text.contains(":\"levels/tree.bsn\"")
    });
}

/// Each would need the other one first, and the game would show neither.
#[gpui_kit::test]
fn a_scene_that_has_this_one_in_it_is_refused_with_a_reason(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn", "town.bsn"]);
    write(
        &folder.join("assets/town.bsn"),
        "#Town Children [ #Herd :\"herd.bsn\" ]",
    )
    .unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("herd.bsn", window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    open_add(window, cx);
    wait_without("still looks for the files", cx);
    for key in ["t", "o", "w", "n"] {
        press(window, key, cx);
    }
    wait_words("town.bsn", cx);
    press(window, "enter", cx);
    wait_words("herd.bsn would be inside itself", cx);
    wait_without("herd.bsn, Not saved yet", cx);
}

/// Somebody wrote the files by hand, and an undo brings the same back later.
#[gpui_kit::test]
fn two_scenes_inside_each_other_are_named_and_one_click_takes_one_out(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn", "town.bsn"]);
    let assets = folder.join("assets");
    write(&assets.join("town.bsn"), "#Town :\"herd.bsn\"").unwrap();
    write(&assets.join("herd.bsn"), "#Herd :\"town.bsn\"").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("herd.bsn", window, cx);
    let says =
        "town.bsn and herd.bsn are inside each other, so a game shows nothing of this scene.";
    wait_words(says, cx);
    wait_id("take-out", cx);
    click("take-out", cx);
    wait_without(says, cx);
    wait_words("herd.bsn, Not saved yet", cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(says, cx);
    press(window, keys("cmd-shift-z", "ctrl-shift-z"), cx);
    wait_without(says, cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the save", cx, |_| {
        let text = fs::read_to_string(assets.join("herd.bsn")).unwrap();
        text.trim() == "#Herd"
    });
}

/// People know these things by other names.
#[gpui_kit::test]
fn the_search_knows_the_names_of_other_programs(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("herd.bsn", window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    open_add(window, cx);
    for key in ["t", "o", "r", "u", "s"] {
        press(window, key, cx);
    }
    wait_without("Cube", cx);
    wait_words("Ring", cx);
}
