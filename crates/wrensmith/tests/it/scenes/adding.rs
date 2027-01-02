// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Adding something to the scene in the view.

use gpui_kit::test::ElementSnapshot;
use gpui_kit::{Pixels, Size};

use super::kept::wait_without;
use super::*;

fn open_add(window: AnyWindowHandle, cx: &mut TestAppContext) {
    press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
}

/// Somebody new sees no menu and knows no keys.
#[gpui_kit::test]
fn the_plus_beside_the_search_of_the_tree_opens_the_window(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn"]);
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    let has_plus = |cx: &mut TestAppContext| {
        look(window, cx, |window| {
            !window.find_all("add-to-scene").is_empty()
        })
    };
    assert_eq!(has_plus(cx), Some(false), "no scene is open");
    choose("herd.bsn", window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    let (button, icon) = look(window, cx, |window| {
        let button = window.find("add-to-scene").bounds();
        let icons = window.find_all("icon");
        let mut icons = icons.iter().map(ElementSnapshot::bounds);
        let icon = icons.find(|icon| button.contains(&icon.center()));
        (button.size, icon.map(|icon| icon.size))
    })
    .unwrap();
    let is = |size: Size<Pixels>, width, height| {
        (size.width - px(width)).abs() <= px(1.) && (size.height - px(height)).abs() <= px(1.)
    };
    assert!(is(button, 32., 28.), "{button:?}");
    assert!(icon.is_some_and(|icon| is(icon, 20., 20.)), "{icon:?}");
    click("add-to-scene", cx);
    wait_id("add", cx);
    wait_words("What do you want to add?", cx);
    press(window, "escape", cx);
    wait_until_closed(cx);

    // The next stop after the search, and the focus comes back to it.
    click("find-thing", cx);
    press(window, "tab", cx);
    let has_focus = |cx: &mut TestAppContext| {
        look(window, cx, |window| window.find("add-to-scene").focused()).flatten()
    };
    assert_eq!(has_focus(cx), Some(true));
    press(window, "enter", cx);
    wait_words("What do you want to add?", cx);
    press(window, "escape", cx);
    wait_until_closed(cx);
    assert_eq!(has_focus(cx), Some(true));
}

fn wait_until_closed(cx: &mut TestAppContext) {
    wait_without("What do you want to add?", cx);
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
    wait_words("Cylinder", cx);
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

/// A new project has a cube in the middle of the view, and nobody sees what is inside that. Each thing is one step.
#[gpui_kit::test]
fn a_shape_comes_on_top_of_what_stands_there_and_a_lamp_does_not(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["crate.bsn"]);
    let scene = folder.join("assets/crate.bsn");
    let text = || fs::read_to_string(&scene).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("crate.bsn", window, cx);
    wait_for("the picture", cx, draws("crate.bsn"));
    for (name, height) in [("ball", "1.5"), ("lamp", "2.0"), ("floor", "0.0")] {
        open_add(window, cx);
        let ground = desk.path("programs/ground");
        wait_so("the answer about the ground", cx, |_| ground.exists());
        fs::remove_file(ground).unwrap();
        for key in name.chars() {
            press(window, &key.to_string(), cx);
        }
        press(window, "enter", cx);
        wait_words("crate.bsn, Not saved yet", cx);
        press(window, keys("cmd-s", "ctrl-s"), cx);
        wait_without("Not saved yet", cx);
        let place = format!("x: 3.0, y: {height}, z: 0.0");
        assert!(text().contains(&place), "{name}: {}", text());
        press(window, keys("cmd-z", "ctrl-z"), cx);
        wait_words("crate.bsn, Not saved yet", cx);
        press(window, keys("cmd-s", "ctrl-s"), cx);
        wait_without("Not saved yet", cx);
        assert_eq!(text(), HUT);
    }
}

/// Right-clicks in the view, and chooses "Add something…". On macOS and Windows the menu belongs to the system, so there
/// the test does what the item does.
fn add_at(down: f32, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let view = look(window, cx, |window| window.find("view").bounds()).unwrap();
    let at = view.origin + point(px(300.), px(down));
    let bars = look(window, cx, |window| {
        let bars = window.find_all_by_role(Role::Toolbar);
        bars.iter().any(|bar| bar.bounds().contains(&at))
    });
    assert_eq!(bars, Some(false), "a bar is over the view there");
    let none = Modifiers::default();
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_move(at, None, none);
    person.simulate_mouse_down(at, MouseButton::Right, none);
    person.simulate_mouse_up(at, MouseButton::Right, none);
    cx.run_until_parked();
    if cfg!(any(target_os = "macos", windows)) {
        cx.update_window(window, |_, window, cx| {
            let add = cx.build_action("scene::AddHere", None).unwrap();
            window.dispatch_action(add, cx);
        })
        .unwrap();
    } else {
        // The engine says first what is under the pointer.
        wait_for("the menu", cx, |window| {
            let items = window.find_all_by_role(Role::MenuItem);
            items.iter().any(|it| it.label() == Some("Add something…"))
        });
        let item = look(window, cx, |window| {
            let items = window.find_all_by_role(Role::MenuItem);
            let mut items = items.iter();
            let item = items.find(|it| it.label() == Some("Add something…"));
            item.map(|item| item.bounds().center())
        });
        click_at(window, item.flatten().unwrap(), cx);
    }
    wait_id("add", cx);
}

/// The engine never says where the click was, and the window comes all the same.
#[gpui_kit::test]
fn without_an_answer_it_comes_where_the_person_looks(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["silent.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("silent.bsn", window, cx);
    wait_for("the picture", cx, draws("silent.bsn"));
    add_at(200., window, cx);
    wait_words("What do you want to add?", cx);
    for key in ["c", "u", "b", "enter"] {
        press(window, key, cx);
    }
    wait_words("silent.bsn, Not saved yet", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without("Not saved yet", cx);
    let text = fs::read_to_string(folder.join("assets/silent.bsn")).unwrap();
    assert!(text.contains("x: 3.0, y: 0.5, z: 0.0"), "{text}");
}

/// The view says where the click is. In the sky nothing is, and then it comes where the person looks.
#[gpui_kit::test]
fn a_right_click_adds_something_at_its_place(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn"]);
    let text = || fs::read_to_string(folder.join("assets/herd.bsn")).unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    activate(window, cx);
    choose("herd.bsn", window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    for (down, asks, place) in [
        (
            200.,
            "What do you want to add here?",
            "x: 7.0, y: 1.5, z: 2.0",
        ),
        (60., "What do you want to add?", "x: 3.0, y: 0.5, z: 0.0"),
    ] {
        add_at(down, window, cx);
        wait_words(asks, cx);
        for key in ["c", "u", "b", "enter"] {
            press(window, key, cx);
        }
        wait_words("herd.bsn, Not saved yet", cx);
        press(window, keys("cmd-s", "ctrl-s"), cx);
        wait_without("Not saved yet", cx);
        assert!(text().contains(place), "{asks}: {}", text());
        press(window, keys("cmd-z", "ctrl-z"), cx);
        wait_words("herd.bsn, Not saved yet", cx);
        press(window, keys("cmd-s", "ctrl-s"), cx);
        wait_without("Not saved yet", cx);
        assert_eq!(text(), HUT, "it is one step");
    }
}

/// The second time, the same thing is the first one.
#[gpui_kit::test]
fn a_picture_is_added_with_the_keys_and_stands_first_the_next_time(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("herd.bsn", window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    open_add(window, cx);
    press(window, "right", cx);
    press(window, "enter", cx);
    wait_words("herd.bsn, Not saved yet", cx);
    let kept = desk.folders().unwrap().data().join("things.toml");
    wait_so("the used thing", cx, |_| kept.is_file());
    // The clock of a test runs ahead of the disk, so the window can come without what was used.
    let has_lately = (0..20).any(|_| {
        open_add(window, cx);
        let has = all_words(cx).iter().any(|it| it == "Used lately");
        if !has {
            press(window, "escape", cx);
        }
        has
    });
    assert!(has_lately);
    press(window, "enter", cx);
    open_add(window, cx);
    for key in ["e", "m", "p", "t", "y", "enter"] {
        press(window, key, cx);
    }
    wait_so("all three in the file", cx, |cx| {
        press(window, keys("cmd-s", "ctrl-s"), cx);
        let text = fs::read_to_string(folder.join("assets/herd.bsn")).unwrap();
        text.matches("#Ball").count() == 2 && text.contains("#Empty")
    });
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
fn a_flat_scene_gets_only_an_empty_thing(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["flat.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("flat.bsn", window, cx);
    wait_for("the picture", cx, draws("flat.bsn"));
    open_add(window, cx);
    wait_words("and this one is in 2D", cx);
    press(window, "enter", cx);
    wait_words("flat.bsn, Not saved yet", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without("Not saved yet", cx);
    let text = fs::read_to_string(folder.join("assets/flat.bsn")).unwrap();
    // What is drawn over each other starts at 0, and a group at the place of the camera would be behind it.
    assert!(text.contains("#Empty") && text.contains("z: 0.0"), "{text}");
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
fn scenes_inside_each_other_are_named_and_one_click_takes_one_out(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn", "town.bsn", "farm.bsn"]);
    let assets = folder.join("assets");
    let place = "bevy_transform::components::transform::Transform";
    let herd = format!("#Herd Children [ #Town :\"town.bsn\" {place} -- #Kept :\"town.bsn\" ]");
    write(&assets.join("herd.bsn"), &herd).unwrap();
    write(&assets.join("town.bsn"), "#Town :\"farm.bsn\"").unwrap();
    write(&assets.join("farm.bsn"), "#Farm :\"herd.bsn\"").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("herd.bsn", window, cx);
    let says =
        "farm.bsn and herd.bsn are inside each other, so a game shows nothing of this scene.";
    wait_words(says, cx);
    wait_words("Take town.bsn out", cx);
    click("take-out", cx);
    wait_without(says, cx);
    wait_words("herd.bsn, Not saved yet", cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(says, cx);
    press(window, keys("cmd-shift-z", "ctrl-shift-z"), cx);
    wait_without(says, cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    // Only the other scene goes. Somebody chose the names and the places.
    wait_so("the save", cx, |_| {
        let text = fs::read_to_string(assets.join("herd.bsn")).unwrap();
        !text.contains("town.bsn") && text.contains(&format!("#Town {place}"))
    });
}

/// The scene in front has the circle only further inside, and another program repairs it there.
#[gpui_kit::test]
fn the_line_about_a_circle_says_where_it_is_and_goes_when_it_is_repaired(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn", "town.bsn", "farm.bsn"]);
    let assets = folder.join("assets");
    write(&assets.join("herd.bsn"), "#Herd :\"town.bsn\"").unwrap();
    write(&assets.join("town.bsn"), "#Town :\"farm.bsn\"").unwrap();
    write(&assets.join("farm.bsn"), "#Farm :\"town.bsn\"").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("herd.bsn", window, cx);
    let says = "farm.bsn and town.bsn are inside each other, so a game shows nothing of this scene either. \
                You can repair it in one of those two.";
    wait_words(says, cx);
    write(&assets.join("farm.bsn"), "#Farm").unwrap();
    activate(window, cx);
    wait_without(says, cx);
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
    let all = [
        ("sphere", "Ball"),
        ("torus", "Ring"),
        ("plane", "Floor"),
        ("point light", "Lamp"),
        ("pointlight", "Lamp"),
        ("directionallight", "Sun"),
        ("spotlight", "Spotlight"),
        ("cuboid", "Cube"),
        ("camera3d", "Camera"),
    ];
    // None of the names stands anywhere else in the window.
    press(window, "q", cx);
    press(window, "q", cx);
    for (_, name) in all {
        wait_without(name, cx);
    }
    press(window, "escape", cx);
    wait_words("Stairs", cx);
    for (typed, name) in all {
        for key in typed.split("").filter(|key| !key.is_empty()) {
            press(window, if key == " " { "space" } else { key }, cx);
        }
        // What does not fit is gone.
        wait_without("Stairs", cx);
        wait_words(name, cx);
        // The first Escape empties the search.
        press(window, "escape", cx);
        wait_words("Stairs", cx);
    }
}
