// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The panel with the things of a scene (SCN-4).

mod hidden;
mod keys;

use std::fmt::Write as _;
use std::time::Instant;

use gpui_kit::test::TestEventExt;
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
    wait_for_things(cx);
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

/// Waits for the things of the scene. Its own row comes before them.
fn wait_for_things(cx: &mut TestAppContext) {
    wait_for("the things", cx, |window| {
        window.find_all_by_role(Role::TreeItem).len() > 1
    });
}

fn wait_rows(wanted: &str, cx: &mut TestAppContext) {
    wait_for(wanted, cx, |window| rows(window) == wanted);
}

/// Does the same while the clock of the app stands still, for a key right behind a change.
fn wait_rows_for_a_quick_key(wanted: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_for_a_quick_key(wanted, window, cx, |window| rows(window) == wanted);
}

/// Waits while the clock of the app stands still. Else its two seconds for a key can pass before the desk, which works
/// by the clock of the computer, has answered.
fn wait_for_a_quick_key(
    what: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
    is_there: impl Fn(&Window) -> bool,
) {
    let begins = Instant::now();
    loop {
        cx.run_until_parked();
        if look(window, cx, &is_there) == Some(true) {
            return;
        }
        let now = look(window, cx, rows);
        assert!(begins.elapsed() < SOON, "{what} never came: {now:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Clicks in the view and presses these keys before the app can hear what the click chose, however slow this computer is.
fn click_with_keys(keys: &[&str], window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let place = window.find("view").bounds().center();
        window.pointer_down(place, MouseButton::Left, cx);
        window.pointer_up(place, MouseButton::Left, cx);
        for key in keys {
            window.render_frame(cx);
            window.press(key, cx);
        }
    })
    .unwrap();
    cx.run_until_parked();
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

pub(super) fn click_row(
    row: &str,
    keys: Modifiers,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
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
    wait_rows("island.bsn *House *Sun PointLight", cx);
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
    wait_rows("island.bsn *House *Sun PointLight", cx);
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

/// The engine never says what the click chose, and the first letter still goes into the field.
#[gpui_kit::test]
fn a_search_right_behind_a_click_has_every_letter(cx: &mut TestAppContext) {
    let (_desk, _file, window) = open_with_its_file("numb.bsn", TEXT, cx);
    click("view", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text("win", window, cx);
    wait_for("the window", cx, |window| rows(window).contains("Window"));
    let search = look(window, cx, |window| {
        let field = window.find_by_label("Search in this scene");
        field.value().map(ToOwned::to_owned)
    });
    assert_eq!(search.flatten().as_deref(), Some("win"));
}

/// The test says itself when the answer of each click comes: between two letters, and after the search.
#[gpui_kit::test]
fn the_answer_of_a_click_takes_no_letter_and_a_later_click_ends_the_search(
    cx: &mut TestAppContext,
) {
    let (desk, _file, window) = open_with_its_file("tardy.bsn", TEXT, cx);
    let answer = desk.path("programs/answer");
    let typed = |cx: &mut TestAppContext| {
        let typed = look(window, cx, |window| {
            let field = window.find_by_label("Search in this scene");
            field.value().map(ToOwned::to_owned)
        });
        typed.flatten()
    };
    click("view", cx);
    press(window, keys("cmd-f", "ctrl-f"), cx);
    type_text("w", window, cx);
    wait_rows("tardy.bsn House Window", cx);
    fs::write(&answer, "").unwrap();
    wait_words("The click has its answer.", cx);
    assert_eq!(typed(cx).as_deref(), Some("w"));
    type_text("in", window, cx);
    assert_eq!(typed(cx).as_deref(), Some("win"));
    // A key for what is chosen would work on a house that the search did not find.
    wait_rows("tardy.bsn House Window", cx);

    click("view", cx);
    fs::write(&answer, "").unwrap();
    wait_rows("tardy.bsn *House Sun PointLight", cx);
    assert_eq!(typed(cx).as_deref().unwrap_or_default(), "");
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
    wait_rows("island.bsn PointLight *House Door Window Sun", cx);
    click_row("PointLight", Modifiers::default(), window, cx);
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
        "Group",
        "Ungroup",
        "Focus on the selection",
        "Put on the ground",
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
    for _ in 0..11 {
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

#[gpui_kit::test]
fn things_go_into_a_group_and_out_again(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    click_row("PointLight", more(), window, cx);
    press(window, keys("cmd-g", "ctrl-g"), cx);
    wait_rows("island.bsn House *Group", cx);
    press(window, "right", cx);
    wait_rows("island.bsn House *Group Sun PointLight", cx);
    press(window, keys("cmd-shift-g", "ctrl-shift-g"), cx);
    wait_rows("island.bsn House *Sun *PointLight", cx);
    // Something with a life of its own is no group, and says so.
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-shift-g", "ctrl-shift-g"), cx);
    wait_words(
        "This is no group. Only a thing that does nothing but hold others can be ungrouped.",
        cx,
    );
    press(window, "escape", cx);
    undo(window, cx);
    wait_rows("island.bsn House *Group Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn House *Sun *PointLight", cx);
}

/// Nobody waits for the group before the next key.
#[gpui_kit::test]
fn a_quick_key_behind_a_group_is_for_the_group(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    click_row("PointLight", more(), window, cx);
    press(window, keys("cmd-g", "ctrl-g"), cx);
    press(window, "delete", cx);
    // The one beside it is chosen, as after every Delete, also when the rows did not have the group yet.
    wait_rows_for_a_quick_key("island.bsn *House", window, cx);
    undo(window, cx);
    wait_rows("island.bsn House *Group", cx);
}

/// The second one chooses nothing that the first one removed.
#[gpui_kit::test]
fn two_quick_deletes_choose_what_is_still_there(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    press(window, "delete", cx);
    wait_rows_for_a_quick_key("island.bsn *House", window, cx);
    press(window, "delete", cx);
    wait_rows("island.bsn", cx);
    undo(window, cx);
    wait_rows("island.bsn *House", cx);
}

#[gpui_kit::test]
fn a_group_says_when_something_looks_different_in_it(cx: &mut TestAppContext) {
    let (_desk, window) = open_as("island-slant.bsn", TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-g", "ctrl-g"), cx);
    wait_words("It looks different in there", cx);
    wait_rows("island-slant.bsn House *Group PointLight", cx);
}

/// It is one step with the group, and says when both are true.
#[gpui_kit::test]
fn a_group_in_something_without_a_transform_gives_it_one_and_says_so(cx: &mut TestAppContext) {
    let (_desk, file, window) = open_with_its_file("slant-holder.bsn", TEXT, cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, "right", cx);
    wait_rows("slant-holder.bsn *House Door Window Sun PointLight", cx);
    click_row("Window", Modifiers::default(), window, cx);
    press(window, keys("cmd-g", "ctrl-g"), cx);
    wait_words(
        "House has a Transform now, so that what is in it keeps its place. Other things in it can stand elsewhere now. It looks different in there",
        cx,
    );
    let saved = |cx: &mut TestAppContext| {
        press(window, keys("cmd-s", "ctrl-s"), cx);
        cx.run_until_parked();
        fs::read_to_string(&file).unwrap()
    };
    wait_so("both in the file", cx, |cx| {
        let text = saved(cx);
        text.contains("#Group") && text.lines().take(3).any(|line| line.contains("Transform"))
    });
    // The next key is for the group, and not for the house around it.
    wait_rows("slant-holder.bsn House Door *Group Sun PointLight", cx);
    undo(window, cx);
    wait_so("one step back", cx, |cx| saved(cx) == TEXT);
    wait_rows("slant-holder.bsn House Door *Window Sun PointLight", cx);
}

/// What was hidden with its group does not appear without a word.
#[gpui_kit::test]
fn what_was_hidden_with_its_group_stays_hidden(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, keys("cmd-g", "ctrl-g"), cx);
    wait_rows("island.bsn House *Group PointLight", cx);
    press(window, "h", cx);
    wait_rows("island.bsn House *Group, hidden PointLight", cx);
    press(window, keys("cmd-shift-g", "ctrl-shift-g"), cx);
    wait_rows("island.bsn House *Sun, hidden PointLight", cx);
    // Undo gives the mark back to the group alone, so one key shows all of it. Redo hands it on again.
    undo(window, cx);
    wait_rows("island.bsn House *Group, hidden Sun, hidden PointLight", cx);
    click("bar-redo", cx);
    wait_rows("island.bsn House *Sun, hidden PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn House *Group, hidden Sun, hidden PointLight", cx);
    press(window, "h", cx);
    wait_rows("island.bsn House *Group Sun PointLight", cx);
}

#[gpui_kit::test]
fn undo_and_redo_choose_what_the_step_was_about(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("House", Modifiers::default(), window, cx);
    press(window, "delete", cx);
    wait_rows("island.bsn *Sun PointLight", cx);
    undo(window, cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    // It goes again, and nothing is left to choose.
    click_row("Sun", Modifiers::default(), window, cx);
    wait_rows("island.bsn House *Sun PointLight", cx);
    click("bar-redo", cx);
    wait_rows("island.bsn Sun PointLight", cx);
}

/// Undo first brings back what a wrong click lost, and then takes the last edit back. The scene knows nothing of it.
#[gpui_kit::test]
fn a_wrong_click_after_a_long_selection_costs_nothing(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    let all = "island.bsn House *Sun *PointLight";
    click_row("Sun", Modifiers::default(), window, cx);
    click_row("PointLight", more(), window, cx);
    wait_rows(all, cx);
    assert_eq!(look(window, cx, can_undo), Some(false));
    click_row("House", Modifiers::default(), window, cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    wait_for("the button", cx, can_undo);
    click("bar-undo", cx);
    wait_rows(all, cx);
    wait_for("nothing to undo", cx, |window| !can_undo(window));
    // The same with a click in the view, which selects the house.
    click("view", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
    undo(window, cx);
    wait_rows(all, cx);
    assert!(!words(window, cx).iter().any(|it| it.starts_with('●')));

    // A click that loses one thing is no step, and an edit empties the list.
    click_row("House", Modifiers::default(), window, cx);
    press(window, keys("cmd-d", "ctrl-d"), cx);
    wait_rows("island.bsn House *House2 Sun PointLight", cx);
    click_row("Sun", Modifiers::default(), window, cx);
    wait_rows("island.bsn House House2 *Sun PointLight", cx);
    // One press takes the copy back, and what was lost before the copy does not come again.
    undo(window, cx);
    wait_rows("island.bsn House Sun PointLight", cx);
    wait_for("nothing to undo", cx, |window| !can_undo(window));
}

/// The inspector counts all of them and shows the last one.
#[gpui_kit::test]
fn the_inspector_follows_the_tree_and_the_view(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    let shows = |name: &'static str, cx: &mut TestAppContext| {
        wait_for(name, cx, move |window| {
            let fields = window.find_all_by_label("Name of the thing");
            fields.iter().any(|it| it.value() == Some(name))
        });
    };
    click_row("Sun", Modifiers::default(), window, cx);
    shows("Sun", cx);
    click_row("PointLight", more(), window, cx);
    wait_words("2 things are selected.", cx);
    click_row("House", more(), window, cx);
    wait_words("3 things are selected.", cx);
    shows("House", cx);
    click_row("Sun", Modifiers::default(), window, cx);
    shows("Sun", cx);
    wait_for("one thing", cx, |window| {
        window.find_all("several").is_empty()
    });
    // The stand-in selects the house with a click in the view.
    click("view", cx);
    shows("House", cx);
    wait_rows("island.bsn *House Sun PointLight", cx);
}

#[gpui_kit::test]
fn cut_is_one_step_for_everything_in_it(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    click_row("PointLight", more(), window, cx);
    press(window, keys("cmd-x", "ctrl-x"), cx);
    wait_rows("island.bsn House", cx);
    wait_for("the step", cx, can_undo);
    undo(window, cx);
    wait_rows("island.bsn House *Sun *PointLight", cx);
    wait_for("nothing to undo", cx, |window| !can_undo(window));
}

/// Only what Ungroup gave goes away again.
#[gpui_kit::test]
fn a_thing_that_was_hidden_before_its_group_stays_hidden(cx: &mut TestAppContext) {
    let (_desk, window) = open(TEXT, cx);
    click_row("Sun", Modifiers::default(), window, cx);
    press(window, "h", cx);
    wait_rows("island.bsn House *Sun, hidden PointLight", cx);
    click_row("PointLight", more(), window, cx);
    press(window, keys("cmd-g", "ctrl-g"), cx);
    wait_rows("island.bsn House *Group", cx);
    press(window, "h", cx);
    wait_rows("island.bsn House *Group, hidden", cx);
    press(window, keys("cmd-shift-g", "ctrl-shift-g"), cx);
    wait_rows("island.bsn House *Sun, hidden *PointLight, hidden", cx);
    undo(window, cx);
    wait_rows(
        "island.bsn House *Group, hidden Sun, hidden PointLight, hidden",
        cx,
    );
    press(window, "h", cx);
    wait_rows("island.bsn House *Group Sun, hidden PointLight", cx);
}
