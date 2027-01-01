// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with the things of a scene (SCN-4).

use std::fmt::Write as _;
use std::time::Instant;

use gpui_kit::{Pixels, Point};

use super::tools::can_undo;
use super::*;
use crate::menus::unhandled;

const TEXT: &str = "#House
bevy_ecs::hierarchy::Children [
    #Door
    --
    #Window
]
--
#Sun
--
bevy_light::point_light::PointLight
";

/// Opens a scene with this text, and its tree.
fn open(text: &str, cx: &mut TestAppContext) -> (Desk, AnyWindowHandle) {
    open_as("island.bsn", text, cx)
}

fn open_as(scene: &str, text: &str, cx: &mut TestAppContext) -> (Desk, AnyWindowHandle) {
    let (desk, _, window) = open_with_its_file(scene, text, cx);
    (desk, window)
}

fn open_with_its_file(
    scene: &str,
    text: &str,
    cx: &mut TestAppContext,
) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["other.bsn"]);
    write(&folder.join("assets").join(scene), text).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    choose(scene, window, cx);
    wait_for("the picture", cx, draws(scene));
    wait_for("the tree", cx, |window| !rows(window).is_empty());
    (desk, folder.join("assets").join(scene), window)
}

/// Returns the rows as a person reads them. A chosen one has a star.
fn rows(window: &Window) -> String {
    let rows = window.find_all_by_role(Role::TreeItem);
    let rows = rows.iter().map(|row| {
        let star = if row.selected() == Some(true) {
            "*"
        } else {
            ""
        };
        format!("{star}{}", row.label().unwrap_or_default())
    });
    rows.collect::<Vec<_>>().join(" ")
}

fn wait_rows(wanted: &str, cx: &mut TestAppContext) {
    wait_for(wanted, cx, |window| rows(window) == wanted);
}

/// The key that adds a row to the chosen ones.
fn more() -> Modifiers {
    if cfg!(target_os = "macos") {
        Modifiers::command()
    } else {
        Modifiers::control()
    }
}

/// Returns a place in a row, from 0 at its upper edge to 1 at its lower one.
fn place(
    row: &str,
    height: f32,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> Point<Pixels> {
    let bounds = look(window, cx, |window| {
        let rows = window.find_all_by_role(Role::TreeItem);
        let found = rows.iter().find(|it| it.label() == Some(row));
        found.map(gpui_kit::test::ElementSnapshot::bounds)
    });
    let bounds = bounds.flatten().unwrap_or_else(|| panic!("{row}"));
    point(
        bounds.center().x,
        bounds.top() + bounds.size.height * height,
    )
}

fn click_row(row: &str, keys: Modifiers, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let at = place(row, 0.5, window, cx);
    VisualTestContext::from_window(window, cx).simulate_click(at, keys);
}

fn type_text(text: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    for letter in text.chars() {
        press(window, &letter.to_string(), cx);
    }
}

fn undo(window: AnyWindowHandle, cx: &mut TestAppContext) {
    press(window, keys("cmd-z", "ctrl-z"), cx);
}

#[gpui_kit::test]
fn the_tree_and_the_view_choose_the_same_things(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    wait_rows("island.bsn House Sun PointLight", cx);
    // Only the arrow opens a row.
    click_row("House", Modifiers::default(), window, cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    press(window, "right", cx);
    wait_rows("island.bsn *House Door Window Sun PointLight", cx);
    press(window, "shift-down", cx);
    wait_rows("island.bsn *House *Door Window Sun PointLight", cx);
    click_row("Sun", more(), window, cx);
    wait_rows("island.bsn *House *Door Window *Sun PointLight", cx);
    // The stand-in selects its first thing with each click.
    click("view", cx);
    wait_rows("island.bsn *House Door Window Sun PointLight", cx);
}

/// Opens the scene and types a name for the sun, and does not finish it.
fn open_and_type_a_name(cx: &mut TestAppContext) -> (Desk, AnyWindowHandle) {
    let (desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text("moon", window, cx);
    (desk, window)
}

fn wait_for_the_name_in_the_file(window: AnyWindowHandle, desk: &Desk, cx: &mut TestAppContext) {
    let file = desk.games().join("herd/assets/island.bsn");
    wait_so("the name in the file", cx, |_| {
        fs::read_to_string(&file).unwrap().contains("#moon")
    });
    wait_rows("island.bsn House *moon PointLight", cx);
    // The rows have the keys again.
    press(window, "up", cx);
    wait_rows("island.bsn *House moon PointLight", cx);
}

#[gpui_kit::test]
fn a_save_takes_the_name_along_that_is_still_typed(cx: &mut TestAppContext) {
    let (desk, window) = open_and_type_a_name(cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_for_the_name_in_the_file(window, &desk, cx);
}

#[gpui_kit::test]
fn save_all_takes_the_name_along_that_is_still_typed(cx: &mut TestAppContext) {
    let (desk, window) = open_and_type_a_name(cx);
    act(window, "scene::SaveAll", cx);
    wait_for_the_name_in_the_file(window, &desk, cx);
}

/// The question comes, and after Escape the name is a step like any other.
fn is_asked_about_the_name(closes: &str, cx: &mut TestAppContext) {
    let (_desk, window) = open_and_type_a_name(cx);
    act(window, closes, cx);
    wait_id("unsaved-question", cx);
    press(window, "escape", cx);
    wait_rows("island.bsn House *moon PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn House *Sun PointLight", cx);
}

#[gpui_kit::test]
fn closing_a_project_asks_about_a_name_that_is_still_typed(cx: &mut TestAppContext) {
    is_asked_about_the_name("wrensmith::CloseProject", cx);
}

#[gpui_kit::test]
fn the_end_of_the_app_asks_about_a_name_that_is_still_typed(cx: &mut TestAppContext) {
    is_asked_about_the_name("wrensmith::Quit", cx);
}

/// The button of the mouse is still down.
#[gpui_kit::test]
fn closing_asks_about_what_a_person_still_drags(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click("view", cx);
    press(window, "w", cx);
    wait_for("move", cx, super::tools::is_chosen("move"));
    super::tools::begin_a_drag(window, cx);
    wait_for("the drag", cx, can_undo);
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
}

/// Nothing waits for the answer of the desk before the tab closes.
#[gpui_kit::test]
fn closing_asks_about_an_edit_that_is_on_its_way(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click("view", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
}

#[gpui_kit::test]
fn a_thing_gets_another_name_as_one_step_of_undo(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text("moon", window, cx);
    press(window, "enter", cx);
    wait_rows("island.bsn House *moon PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn House *Sun PointLight", cx);
    // Escape keeps the old name, and the rows have the keys again.
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text("star", window, cx);
    press(window, "escape", cx);
    press(window, "up", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    // The mouse does the same. Without a name the row says what the thing is.
    let at = place("PointLight", 0.5, window, cx);
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_click(at, Modifiers::default());
    person.simulate_event(gpui_kit::MouseDownEvent {
        position: at,
        modifiers: Modifiers::default(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    person.simulate_event(gpui_kit::MouseUpEvent {
        position: at,
        modifiers: Modifiers::default(),
        button: MouseButton::Left,
        click_count: 2,
    });
    wait_id("rename", cx);
    type_text("lamp", window, cx);
    click_row("House", Modifiers::default(), window, cx);
    wait_rows("island.bsn *House Sun lamp", cx);
}

#[gpui_kit::test]
fn the_chosen_things_go_as_one_step_of_undo(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("House", Modifiers::default(), window, cx);
    click_row("Sun", more(), window, cx);
    press(window, keys("backspace", "delete"), cx);
    wait_rows("island.bsn *PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn House Sun *PointLight", cx);
    // The scene itself cannot go.
    click_row("island.bsn", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("*island.bsn House Sun PointLight", cx);
    wait_so("nothing to delete", cx, |cx| {
        unhandled(window, cx)
            .unwrap()
            .contains(&"Delete".to_owned())
    });
}

#[gpui_kit::test]
fn the_keys_move_things_in_the_tree(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "alt-up", cx);
    wait_rows("island.bsn *Sun House PointLight", cx);
    press(window, "alt-down", cx);
    wait_rows("island.bsn House *Sun PointLight", cx);
    press(window, "alt-right", cx);
    wait_rows("island.bsn House Door Window *Sun PointLight", cx);
    press(window, "alt-up", cx);
    wait_rows("island.bsn House Door *Sun Window PointLight", cx);
    press(window, "alt-left", cx);
    wait_rows("island.bsn House Door Window *Sun PointLight", cx);
    for _ in 0..5 {
        undo(window, cx);
    }
    wait_rows("island.bsn House Door Window *Sun PointLight", cx);
}

/// The keys of the rows do nothing to the scene while a person types a name.
#[gpui_kit::test]
fn the_field_for_a_name_has_its_keys_for_itself(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    for key in ["backspace", "backspace", "delete", "alt-up", "alt-right"] {
        press(window, key, cx);
    }
    type_text("moon", window, cx);
    press(window, "enter", cx);
    wait_rows("island.bsn House *moon PointLight", cx);
}

#[gpui_kit::test]
fn a_typed_name_stays_when_another_scene_comes(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    type_text("moon", window, cx);
    // Nothing takes the focus from the field before.
    let other = serde_json::json!({ "tab": "scene:assets/other.bsn" });
    act_with(window, "panel::Open", other, cx);
    wait_rows("other.bsn Hut", cx);
    go_to("island.bsn", window, cx);
    wait_rows("island.bsn House *moon PointLight", cx);
}

/// With the old choice back for a moment, the next Delete would take the wrong thing.
#[gpui_kit::test]
fn late_news_of_an_engine_brings_no_old_choice_back(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-late.bsn", TEXT, cx);
    for (row, wanted) in [
        ("House", "*House Sun"),
        ("Sun", "House *Sun"),
        ("House", "*House Sun"),
    ] {
        click_row(row, Modifiers::default(), window, cx);
        wait_rows(&format!("island-late.bsn {wanted} PointLight"), cx);
    }
    let began = Instant::now();
    while began.elapsed() < Duration::from_millis(1_200) {
        cx.run_until_parked();
        let now = look(window, cx, rows).unwrap();
        assert_eq!(now, "island-late.bsn *House Sun PointLight");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[gpui_kit::test]
fn copied_things_come_behind_what_is_chosen_also_in_another_scene(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn House Sun PointLight", cx);
    click_row("House", Modifiers::default(), window, cx);
    click_row("Sun", more(), window, cx);
    press(window, keys("cmd-x", "ctrl-x"), cx);
    wait_rows("island.bsn PointLight", cx);
    // The tree of a scene comes to the front with the scene.
    let list = serde_json::json!({ "tab": "scenes" });
    act_with(window, "panel::Open", list, cx);
    choose("other.bsn", window, cx);
    wait_rows("other.bsn Hut", cx);
    // The 3D view has the keyboard now, and the command works there too.
    press(window, keys("cmd-v", "ctrl-v"), cx);
    wait_rows("other.bsn Hut *House *Sun", cx);
    undo(window, cx);
    wait_rows("other.bsn Hut", cx);
    go_to("island.bsn", window, cx);
    undo(window, cx);
    wait_rows("island.bsn House Sun PointLight", cx);
}

#[gpui_kit::test]
fn the_keys_for_the_chosen_things_count_in_the_view_too(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    // The stand-in selects its first thing with each click.
    click("view", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    press(window, "f2", cx);
    wait_id("rename", cx);
    // In a text these keys are for the text.
    type_text("hut", window, cx);
    press(window, "backspace", cx);
    press(window, "enter", cx);
    wait_rows("island.bsn *hu Sun PointLight", cx);
    // In another panel the clipboard is not for the scene.
    let list = serde_json::json!({ "tab": "scenes" });
    act_with(window, "panel::Open", list, cx);
    press(window, keys("cmd-x", "ctrl-x"), cx);
    act_with(
        window,
        "panel::Open",
        serde_json::json!({ "tab": "scene" }),
        cx,
    );
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island.bsn hu *hu2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn hu Sun PointLight", cx);
    click("view", cx);
    wait_rows("island.bsn *hu Sun PointLight", cx);
    press(window, "delete", cx);
    wait_rows("island.bsn Sun PointLight", cx);
}

/// The engine answers the choice of the tree only after the click, and the click counts.
#[gpui_kit::test]
fn a_click_in_the_view_counts_after_a_choice_in_the_tree(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-gap.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    click("view", cx);
    wait_rows("island-gap.bsn *House Sun PointLight", cx);
}

fn can_redo(window: &Window) -> bool {
    let redo = window.find_all("bar-redo");
    redo.iter().any(|it| it.disabled() != Some(true))
}

/// Chooses the sun, then clicks on the house in the view, and presses a key before the engine said what that chose.
fn quick(key: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    click_row("Sun", Modifiers::default(), window, cx);
    wait_for("the sun", cx, |window| rows(window).contains("*Sun"));
    click("view", cx);
    press(window, key, cx);
}

#[gpui_kit::test]
fn a_key_right_after_a_click_is_for_what_the_click_chose(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    // Nothing is chosen before.
    click("view", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun PointLight", cx);

    quick("delete", window, cx);
    wait_rows("island-lazy.bsn Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun PointLight", cx);

    quick(keys("cmd-d", "ctrl-d"), window, cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun PointLight", cx);

    quick(keys("cmd-c", "ctrl-c"), window, cx);
    wait_so("the copy", cx, |cx| cx.read_from_clipboard().is_some());
    quick(keys("cmd-v", "ctrl-v"), window, cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun PointLight", cx);
    quick(keys("cmd-x", "ctrl-x"), window, cx);
    wait_rows("island-lazy.bsn Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun PointLight", cx);

    // Undo comes behind what waits for the click. This copy leaves nothing to do again.
    quick(keys("cmd-d", "ctrl-d"), window, cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
    quick("delete", window, cx);
    undo(window, cx);
    wait_for("the step to do again", cx, can_redo);
    let now = look(window, cx, rows).unwrap().replace('*', "");
    assert_eq!(now, "island-lazy.bsn House House2 Sun PointLight");
}

#[gpui_kit::test]
fn an_arrow_right_after_a_click_moves_what_the_click_chose(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with_its_file("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    press(window, "w", cx);
    wait_for("move", cx, super::tools::is_chosen("move"));
    quick("right", window, cx);
    wait_for("the step", cx, can_undo);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the file", cx, |_| {
        fs::read_to_string(&file).unwrap().contains("translation")
    });
    let text = fs::read_to_string(&file).unwrap();
    let (house, sun) = text.split_once("#Sun").unwrap();
    assert!(house.contains("translation"), "{text}");
    assert!(!sun.contains("translation"), "{text}");
}

/// What was pressed behind the key that did nothing does nothing either, but a save always saves.
#[gpui_kit::test]
fn nothing_goes_when_the_view_does_not_say_what_a_click_chose(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with_its_file("island-numb.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-numb.bsn House Sun *Sun2 PointLight", cx);
    click("view", cx);
    press(window, "delete", cx);
    undo(window, cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_words("The 3D view was too busy to say what you clicked on", cx);
    wait_so("the save", cx, |_| {
        fs::read_to_string(&file).unwrap().contains("#Sun2")
    });
    let now = look(window, cx, rows).unwrap().replace('*', "");
    assert_eq!(now, "island-numb.bsn House Sun Sun2 PointLight");
}

/// The save shows that nothing waits any more.
#[gpui_kit::test]
fn a_key_long_after_an_unclear_click_takes_nothing_else(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with_its_file("island-lazy-numb.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-lazy-numb.bsn House Sun *Sun2 PointLight", cx);
    click("view", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the save", cx, |_| {
        fs::read_to_string(&file).unwrap().contains("#Sun2")
    });
    press(window, "delete", cx);
    wait_words("The 3D view was too busy to say what you clicked on", cx);
    wait_rows("island-lazy-numb.bsn House Sun *Sun2 PointLight", cx);
    // A new choice counts again, also of the row that is blue already.
    click_row("Sun2", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island-lazy-numb.bsn House Sun *PointLight", cx);
}

/// The picture is an old one or not there, so nobody knows what is below the pointer.
#[gpui_kit::test]
fn a_click_on_a_dim_view_chooses_nothing_and_delete_says_so(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["other.bsn"]);
    write(&folder.join("assets/island-waits.bsn"), TEXT).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    choose("island-waits.bsn", window, cx);
    wait_rows("island-waits.bsn House Sun PointLight", cx);
    click_row("Sun", Modifiers::default(), window, cx);
    wait_rows("island-waits.bsn House *Sun PointLight", cx);
    click("view", cx);
    press(window, "delete", cx);
    wait_words("The 3D view was too busy to say what you clicked on", cx);
    wait_rows("island-waits.bsn House *Sun PointLight", cx);
}

/// All of these wait for the click, and go together.
#[gpui_kit::test]
fn quick_keys_each_count_for_what_the_one_before_left(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    press(window, "delete", cx);
    press(window, "delete", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House House2 House3 Sun PointLight", cx);
    click("view", cx);
    press(window, keys("cmd-x", "ctrl-x"), cx);
    press(window, keys("cmd-v", "ctrl-v"), cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    press(window, "delete", cx);
    wait_rows("island-lazy.bsn House2 House3 Sun PointLight House", cx);
}

/// The step makes the desk slower than the view, so the copy comes after the answer about the click.
#[gpui_kit::test]
fn a_click_counts_more_than_a_copy_from_before_it(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy-behind.bsn", TEXT, cx);
    step_and_copy(window, cx);
    click("view", cx);
    press(window, "delete", cx);
    wait_for("the copy alone", cx, |window| {
        rows(window).replace('*', "") == "island-lazy-behind.bsn House2 Sun PointLight"
    });
}

/// Chooses the house, moves it with a key and makes a copy.
fn step_and_copy(window: AnyWindowHandle, cx: &mut TestAppContext) {
    click("view", cx);
    press(window, keys("cmd-c", "ctrl-c"), cx);
    wait_so("the answer about the click", cx, |cx| {
        cx.read_from_clipboard().is_some()
    });
    press(window, "w", cx);
    wait_for("move", cx, super::tools::is_chosen("move"));
    press(window, "right", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
}

/// The desk waits ten seconds for the step, and Delete would take the original meanwhile.
#[gpui_kit::test]
fn delete_behind_a_copy_that_takes_too_long_says_so(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-stuck.bsn", TEXT, cx);
    step_and_copy(window, cx);
    press(window, keys("cmd-v", "ctrl-v"), cx);
    press(window, "delete", cx);
    wait_words("The scene did not take it. Try again.", cx);
    let now = look(window, cx, rows).unwrap();
    assert!(now.contains("House"), "{now}");
}

#[gpui_kit::test]
fn undo_behind_cut_takes_only_the_cut_back(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-lazy.bsn House Sun *Sun2 PointLight", cx);
    undo(window, cx);
    wait_for("no copy", cx, |window| !rows(window).contains("Sun2"));
    press(window, keys("cmd-shift-z", "ctrl-shift-z"), cx);
    wait_for("the copy", cx, |window| rows(window).contains("Sun2"));
    click("view", cx);
    press(window, keys("cmd-x", "ctrl-x"), cx);
    undo(window, cx);
    wait_for("the step to do again", cx, can_redo);
    let now = |cx: &mut TestAppContext| look(window, cx, rows).unwrap().replace('*', "");
    assert_eq!(now(cx), "island-lazy.bsn House Sun Sun2 PointLight");
    undo(window, cx);
    wait_for("no copy", cx, |window| !rows(window).contains("Sun2"));
    press(window, keys("cmd-shift-z", "ctrl-shift-z"), cx);
    wait_for("the copy", cx, |window| rows(window).contains("Sun2"));
}

#[gpui_kit::test]
fn paste_right_behind_copy_has_the_new_text(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-c", "ctrl-c"), cx);
    wait_so("the sun", cx, |cx| cx.read_from_clipboard().is_some());
    click("view", cx);
    press(window, keys("cmd-c", "ctrl-c"), cx);
    press(window, keys("cmd-v", "ctrl-v"), cx);
    wait_rows("island-lazy.bsn House *House2 Sun PointLight", cx);
}

/// The person does not wait for the key before they go to another tab.
#[gpui_kit::test]
fn a_key_works_in_its_scene_also_when_another_tab_comes(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    quick("delete", window, cx);
    go_to("other.bsn", window, cx);
    wait_rows("other.bsn Hut", cx);
    go_to("island-lazy.bsn", window, cx);
    wait_rows("island-lazy.bsn Sun PointLight", cx);
}

#[gpui_kit::test]
fn closing_asks_about_a_key_that_waits_for_a_click(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    quick("delete", window, cx);
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
}

#[gpui_kit::test]
fn undo_is_heard_behind_the_very_first_edit(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    undo(window, cx);
    wait_for("the step to do again", cx, can_redo);
    wait_for("no copy", cx, |window| !rows(window).contains("House2"));
}

#[gpui_kit::test]
fn a_row_chosen_right_behind_a_click_counts(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click("view", cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island-lazy.bsn House *PointLight", cx);
}

/// The news about the click can overtake the answer to the choice that the app made itself before.
#[gpui_kit::test]
fn a_click_counts_after_a_choice_that_the_app_made(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-hush.bsn", TEXT, cx);
    click("view", cx);
    wait_rows("island-hush.bsn *House Sun PointLight", cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island-hush.bsn House *House2 Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island-hush.bsn House Sun PointLight", cx);
    click("view", cx);
    wait_rows("island-hush.bsn *House Sun PointLight", cx);
}

#[gpui_kit::test]
fn the_search_finds_things_wherever_they_are(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click("view", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text("WIN", window, cx);
    // The house was chosen, and the search only shows it as the place of the window.
    wait_rows("island.bsn House Window", cx);
    press(window, "enter", cx);
    wait_rows("island.bsn House *Window", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text("x", window, cx);
    wait_words("Nothing here has this name.", cx);
    press(window, "escape", cx);
    wait_rows("island.bsn House Sun PointLight", cx);
}

/// The row of the scene is the first one, and a search does not find it.
#[gpui_kit::test]
fn a_search_begins_while_the_scene_itself_is_chosen(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("island.bsn", Modifiers::default(), window, cx);
    wait_rows("*island.bsn House Sun PointLight", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text("win", window, cx);
    wait_rows("island.bsn House Window", cx);
    press(window, "enter", cx);
    wait_rows("island.bsn House *Window", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    press(window, "escape", cx);
    press(window, "home", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text("sun", window, cx);
    wait_rows("island.bsn Sun", cx);
}

/// Opens the scene and searches in it.
fn search(text: &str, words: &str, cx: &mut TestAppContext) -> (Desk, AnyWindowHandle) {
    let (desk, window) = open(text, cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text(words, window, cx);
    (desk, window)
}

#[gpui_kit::test]
fn only_what_the_search_found_is_deleted(cx: &mut TestAppContext) {
    let (_desk, window) = search(TEXT, "in", cx);
    wait_rows("island.bsn House Window PointLight", cx);
    press(window, "enter", cx);
    wait_rows("island.bsn House *Window PointLight", cx);
    // The next one that was found comes after it, and then none.
    press(window, "delete", cx);
    wait_rows("island.bsn *PointLight", cx);
    press(window, "delete", cx);
    wait_words("Nothing here has this name.", cx);
    press(window, "delete", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    press(window, "escape", cx);
    wait_rows("island.bsn House Sun", cx);
}

#[gpui_kit::test]
fn select_all_takes_what_the_search_found(cx: &mut TestAppContext) {
    let (_desk, window) = search(TEXT, "o", cx);
    wait_rows("island.bsn *House Door Window PointLight", cx);
    type_text("o", window, cx);
    wait_rows("island.bsn House Door", cx);
    press(window, "enter", cx);
    press(window, keys("cmd-a", "ctrl-a"), cx);
    wait_rows("island.bsn House *Door", cx);
    // The keys and the mouse do not choose the house either.
    press(window, "up", cx);
    click_row("House", Modifiers::default(), window, cx);
    wait_rows("island.bsn House *Door", cx);
    press(window, "delete", cx);
    wait_words("Nothing here has this name.", cx);
    undo(window, cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    press(window, "escape", cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, "right", cx);
    wait_rows("island.bsn *House Door Window Sun PointLight", cx);
}

/// What the search hides is not chosen any more, and a click in the view on something else ends the search.
#[gpui_kit::test]
fn a_search_and_the_choice_tell_the_same(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("House", Modifiers::default(), window, cx);
    click_row("Sun", more(), window, cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text("sun", window, cx);
    wait_rows("island.bsn *Sun", cx);
    click("view", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text("sun", window, cx);
    wait_rows("island.bsn Sun", cx);
    press(window, "enter", cx);
    press(window, "delete", cx);
    wait_words("Nothing here has this name.", cx);
    // Another scene has its own things, and nobody searched in them.
    let list = serde_json::json!({ "tab": "scenes" });
    act_with(window, "panel::Open", list, cx);
    choose("other.bsn", window, cx);
    wait_rows("other.bsn Hut", cx);
}

/// Returns how many rows say that they are hidden and that they are locked.
fn marks(window: &Window) -> [usize; 2] {
    let buttons = window.find_all_by_role(Role::Button);
    let count = |says: &str| {
        let says = |label: &str| label.contains(says);
        let said = buttons.iter().filter_map(|button| button.label());
        said.filter(|label| says(label)).count()
    };
    [count(" is hidden here"), count(" is locked")]
}

/// Clicks on the first mark that says this.
fn click_mark(says: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let at = look(window, cx, |window| {
        let buttons = window.find_all_by_role(Role::Button);
        let mut marks = buttons.iter().filter(|button| {
            let label = button.label();
            label.is_some_and(|label| label.contains(says))
        });
        marks.next().map(|mark| mark.bounds().center())
    });
    click_at(window, at.flatten().unwrap(), cx);
}

#[gpui_kit::test]
fn what_is_hidden_or_locked_is_so_again_after_a_restart(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["other.bsn"]);
    let file = folder.join("assets/island.bsn");
    write(&file, TEXT).unwrap();
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    activate(window, cx);
    choose("island.bsn", window, cx);
    wait_for("the tree", cx, |window| !rows(window).is_empty());
    click_row("House", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_for("one that is hidden", cx, |window| marks(window) == [1, 0]);
    press(window, "right", cx);
    // What is inside is hidden along with it, and the eye stays where a click shows it all again.
    let says = |window: &Window, says: &str| {
        let rows = window.find_all_by_role(Role::TreeItem);
        rows.iter().any(|row| row.label() == Some(says))
    };
    wait_for("what is in it", cx, |window| says(window, "Window, hidden"));
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "l", cx);
    wait_for("one that is locked", cx, |window| marks(window) == [1, 1]);
    click_mark("House is hidden here", window, cx);
    wait_for("nothing that is hidden", cx, |window| {
        marks(window) == [0, 1] && says(window, "Window")
    });
    // The name of the other one still fits after an edit before it.
    click_row("Window", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_for("the other one", cx, |window| marks(window) == [1, 1]);
    click_row("Door", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_for("the edit", cx, |window| !rows(window).contains("Door"));
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the file", cx, |_| {
        !fs::read_to_string(&file).unwrap().contains("Door")
    });
    wait_so("the list", cx, |_| {
        closed_scenes(&desk).contains("[[0, \"House\", 0, \"Window\"]]")
    });
    cx.quit();

    fs::remove_file(desk.path("programs/inputs")).unwrap();
    let cx = &mut cx.new_app();
    start(&desk, cx);
    open_folder(&folder, cx);
    // The tab of the scene comes back too.
    let window = wait_id("view", cx);
    wait_for("the picture", cx, draws("island.bsn"));
    // The engine hears it before it gets the scene, so nobody sees for a moment what is hidden.
    let hears = || {
        let all = inputs(&desk).into_iter();
        let all = all.filter(|line| line.contains("island.bsn") && line.contains("hidden: [Th"));
        all.map(|line| line.ends_with("is shown: false"))
            .collect::<Vec<_>>()
    };
    wait_for("the marks", cx, |window| marks(window) == [0, 1]);
    assert_eq!(hears(), [true]);
    let list = serde_json::json!({ "tab": "scenes" });
    activate(window, cx);
    go_to("island.bsn", window, cx);
    act(window, "panel::CloseTab", cx);
    wait_for("no tab", cx, |window| {
        let tabs = window.find_all_by_role(Role::Tab);
        !tabs.iter().any(|tab| tab.label() == Some("island.bsn"))
    });
    act_with(window, "panel::Open", list.clone(), cx);
    choose("other.bsn", window, cx);
    wait_for("the other picture", cx, draws("other.bsn"));
    act_with(window, "panel::Open", list, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    wait_for("the marks", cx, |window| marks(window) == [0, 1]);
    wait_so("the engine hears it again", cx, |_| hears().len() == 2);
    assert_eq!(hears(), [true, true]);
}

/// Nobody changes in the 3D view what they do not see there.
#[gpui_kit::test]
fn the_view_leaves_alone_what_is_hidden(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click("view", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    press(window, "h", cx);
    wait_rows("island.bsn *House, hidden Sun PointLight", cx);
    // Copying changes nothing. A copy beside it would be in what nobody sees, when it is inside something hidden.
    press(window, keys("cmd-c", "ctrl-c"), cx);
    wait_so("the copy", cx, |cx| cx.read_from_clipboard().is_some());
    for key in [
        "delete",
        keys("cmd-d", "ctrl-d"),
        keys("cmd-x", "ctrl-x"),
        keys("cmd-v", "ctrl-v"),
    ] {
        press(window, key, cx);
        wait_words(
            "Something that is selected is hidden here. Show it first.",
            cx,
        );
        press(window, "escape", cx);
    }
    wait_rows("island.bsn *House, hidden Sun PointLight", cx);
    // In the tree a person sees what goes.
    click_row("House, hidden", Modifiers::default(), window, cx);
    press(window, "l", cx);
    wait_rows("island.bsn *House, hidden and locked Sun PointLight", cx);
    press(window, "delete", cx);
    wait_rows("island.bsn *Sun PointLight", cx);
    // It comes back as it was.
    undo(window, cx);
    wait_rows("island.bsn House, hidden and locked *Sun PointLight", cx);
}

/// The view answers only after the key. What counts is the thing that the click chose, and not the one before it.
#[gpui_kit::test]
fn a_key_right_behind_a_click_asks_whether_that_thing_is_hidden(cx: &mut TestAppContext) {
    const SAYS: &str = "Something that is selected is hidden here. Show it first.";
    let (_desk, window) = open_as("island-lazy.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_rows("island-lazy.bsn House *Sun, hidden PointLight", cx);
    click("view", cx);
    press(window, "delete", cx);
    wait_rows("island-lazy.bsn Sun, hidden PointLight", cx);
    undo(window, cx);
    wait_rows("island-lazy.bsn House Sun, hidden PointLight", cx);

    // Hide is for what the click chose too. Undo behind a key that did nothing changes no older work.
    click_row("PointLight", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island-lazy.bsn House *Sun, hidden", cx);
    click("view", cx);
    press(window, "h", cx);
    wait_rows("island-lazy.bsn *House, hidden Sun, hidden", cx);
    click_row("Sun, hidden", Modifiers::default(), window, cx);
    click("view", cx);
    press(window, "delete", cx);
    undo(window, cx);
    wait_words(SAYS, cx);
    wait_rows("island-lazy.bsn *House, hidden Sun, hidden", cx);
}

/// A person who hid the door to look inside still wants to work on the house.
#[gpui_kit::test]
fn what_is_hidden_inside_goes_with_a_thing_and_a_message_says_it(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, "right", cx);
    wait_rows("island.bsn *House Door Window Sun PointLight", cx);
    click_row("Door", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_rows("island.bsn House *Door, hidden Window Sun PointLight", cx);
    click("view", cx);
    wait_rows("island.bsn *House Door, hidden Window Sun PointLight", cx);
    press(window, "delete", cx);
    wait_words("Something hidden was in it and is gone too.", cx);
    wait_rows("island.bsn Sun PointLight", cx);
    click("undo-gone", cx);
    wait_rows("island.bsn House Door, hidden Window Sun PointLight", cx);
    wait_for("no message", cx, |window| {
        window.find_all("undo-gone").is_empty()
    });
}

/// The desk closes with every scene, and counts its things anew when the person trusts the project again.
#[gpui_kit::test]
fn the_same_thing_is_hidden_after_the_trust_ended_and_came_back(cx: &mut TestAppContext) {
    let (desk, window) = open(TEXT, cx);
    let folder = desk.games().join("herd");
    click_row("House", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island.bsn *Sun PointLight", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the file", cx, |_| {
        let text = fs::read_to_string(folder.join("assets/island.bsn"));
        !text.unwrap().contains("House")
    });
    click_row("PointLight", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_rows("island.bsn Sun *PointLight, hidden", cx);
    wait_so("the list", cx, |_| {
        closed_scenes(&desk).contains("PointLight")
    });
    act(window, "wrensmith::StopTrusting", cx);
    click("decide", cx);
    click("trust", cx);
    wait_rows("island.bsn Sun PointLight, hidden", cx);
}

#[gpui_kit::test]
fn the_arrows_leave_alone_what_is_locked(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click("view", cx);
    let can_undo = |cx: &mut TestAppContext| {
        let dead = unhandled(window, cx).unwrap();
        !dead.contains(&"Undo".to_owned())
    };
    press(window, "w", cx);
    press(window, "l", cx);
    wait_rows("island.bsn *House, locked Sun PointLight", cx);
    let locked = "Something that is selected is locked here. Unlock it first.";
    press(window, "right", cx);
    wait_words(locked, cx);
    assert!(!can_undo(cx), "nothing moved");
    press(window, "escape", cx);
    act(window, "palette::OpenPalette", cx);
    type_text("axis", window, cx);
    wait_words(locked, cx);
    // The first one empties the field.
    press(window, "escape", cx);
    press(window, "escape", cx);
    press(window, "l", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    press(window, "right", cx);
    wait_so("the step", cx, can_undo);
}

#[gpui_kit::test]
fn an_empty_view_says_that_everything_is_hidden(cx: &mut TestAppContext) {
    let (desk, window) = open("#House\n--\n#Sun\n", cx);
    click_row("House", Modifiers::default(), window, cx);
    click_row("Sun", more(), window, cx);
    let place = |cx: &mut TestAppContext| look(window, cx, |window| window.find("view").bounds());
    let before = place(cx).unwrap();
    press(window, "h", cx);
    wait_words(
        "Everything in this scene is hidden here. Players still see it.",
        cx,
    );
    assert_eq!(place(cx).unwrap(), before, "the line moves nothing");
    // The one about the file comes first, because two lines would cover a small view.
    let file = desk.games().join("herd/assets/island.bsn");
    let text = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    wait_id("file-gone", cx);
    let lines = look(window, cx, |window| window.find_all("all-hidden").len());
    assert_eq!(lines, Some(0));
    fs::write(&file, text).unwrap();
    click("show-all", cx);
    wait_rows("island.bsn *House *Sun", cx);
    wait_for("no line", cx, |window| {
        window.find_all("show-all").is_empty()
    });
}

/// Carries a row to a place in another one, and lets it go there.
fn carry(row: &str, to: (&str, f32), window: AnyWindowHandle, cx: &mut TestAppContext) {
    let from = place(row, 0.5, window, cx);
    let to = place(to.0, to.1, window, cx);
    let none = Modifiers::default();
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_down(from, MouseButton::Left, none);
    person.simulate_mouse_move(from + point(px(8.), px(0.)), MouseButton::Left, none);
    person.simulate_mouse_move(to, MouseButton::Left, none);
    person.simulate_mouse_move(to + point(px(1.), px(0.)), MouseButton::Left, none);
    person.simulate_mouse_up(to + point(px(1.), px(0.)), MouseButton::Left, none);
}

#[gpui_kit::test]
fn the_mouse_moves_things_in_the_tree(cx: &mut TestAppContext) {
    let (desk, window) = open(TEXT, cx);
    carry("PointLight", ("House", 0.1), window, cx);
    wait_rows("island.bsn PointLight House Sun", cx);
    click_row("PointLight", Modifiers::default(), window, cx);
    click_row("Sun", more(), window, cx);
    carry("Sun", ("House", 0.5), window, cx);
    wait_rows("island.bsn House Door Window *PointLight *Sun", cx);
    undo(window, cx);
    wait_rows("island.bsn *PointLight House Door Window *Sun", cx);
    // Sun holds nothing any more, so below it is the place behind it.
    click_row("PointLight", Modifiers::default(), window, cx);
    carry("PointLight", ("Sun", 0.5), window, cx);
    wait_rows("island.bsn House Door Window Sun *PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn *PointLight House Door Window Sun", cx);
    carry("House", ("Sun", 0.9), window, cx);
    wait_rows("island.bsn *PointLight Sun House Door Window", cx);
    undo(window, cx);
    wait_rows("island.bsn *PointLight House Door Window Sun", cx);
    click_row("Sun", more(), window, cx);
    wait_rows("island.bsn *PointLight House Door Window *Sun", cx);
    // Nothing goes into itself.
    carry("House", ("Door", 0.5), window, cx);
    wait_rows("island.bsn *PointLight House Door Window *Sun", cx);
    // Only the engine knows where a thing stands, so without one the panel says why it stays.
    write(&desk.path("programs/dies"), "").unwrap();
    starts(&desk).last().unwrap().end();
    wait_words("The 3D view does not run", cx);
    carry("House", ("Sun", 0.5), window, cx);
    wait_words("The 3D view has to run for this.", cx);
    wait_rows("island.bsn *PointLight House Door Window *Sun", cx);
}

#[gpui_kit::test]
fn a_right_click_chooses_the_thing_for_its_menu(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    let at = place("Sun", 0.5, window, cx);
    let none = Modifiers::default();
    let mut person = VisualTestContext::from_window(window, cx);
    person.simulate_mouse_down(at, MouseButton::Right, none);
    person.simulate_mouse_up(at, MouseButton::Right, none);
    wait_rows("island.bsn House *Sun PointLight", cx);
    let wanted = [
        "Cut",
        "Copy",
        "Paste",
        "Duplicate",
        "Hide or show",
        "Lock or unlock",
        "Rename",
        "Delete",
    ];
    let items = wait_for("the menu", cx, |window| {
        let items = window.find_all_by_role(Role::MenuItem);
        // The names in the menu bar of the window have the same role.
        let names: Vec<_> = items.iter().filter_map(|item| item.label()).collect();
        names.ends_with(&wanted)
    });
    assert_eq!(items, window);
    let delete = look(window, cx, |window| {
        window.find_by_label("Delete").bounds().center()
    });
    click_at(window, delete.unwrap(), cx);
    wait_rows("island.bsn House *PointLight", cx);
    // The keyboard opens the same menu.
    press(window, "shift-f10", cx);
    for _ in 0..7 {
        press(window, "down", cx);
    }
    press(window, "enter", cx);
    wait_id("rename", cx);
}

#[gpui_kit::test]
fn a_scene_with_5000_things_stays_quick(cx: &mut TestAppContext) {
    let mut text = String::from("#First\n");
    for thing in 1..5_000 {
        writeln!(text, "--\n#Thing{thing}").unwrap();
    }
    let (_desk, window) = open(&text, cx);
    click_row("First", Modifiers::default(), window, cx);
    let began = Instant::now();
    for _ in 0..50 {
        press(window, "down", cx);
    }
    press(window, "end", cx);
    wait_for("the last row", cx, |window| {
        rows(window).ends_with("*Thing4999")
    });
    press(window, "delete", cx);
    wait_for("one fewer", cx, |window| {
        rows(window).ends_with("*Thing4998")
    });
    press(window, keys("cmd-a", "ctrl-a"), cx);
    press(window, "delete", cx);
    wait_rows("*island.bsn", cx);
    let took = began.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
}
