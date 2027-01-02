// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saving, undo and redo in the window of a project.

use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;

use super::kept::{keep_work, wait_without};
use super::*;

const NOT_SAVED: &str = "herd.bsn, Not saved yet";

/// What another program writes.
const TREE: &str = "#Tree\n";

/// Opens a scene with one edit that no file has, and returns its file.
fn with_work(cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["herd.bsn"]);
    let game = ProjectRoot::open(&folder).unwrap();
    keep_work(&desk, &folder, "herd.bsn", identity(&game));
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words(NOT_SAVED, cx);
    choose(NOT_SAVED, window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    (desk, folder.join("assets/herd.bsn"), window)
}

fn huts(file: &Path) -> usize {
    fs::read_to_string(file).unwrap().matches("#Hut").count()
}

#[gpui_kit::test]
fn keys_and_buttons_undo_redo_and_save_the_scene_in_the_view(cx: &mut TestAppContext) {
    let (_desk, file, window) = with_work(cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_without(NOT_SAVED, cx);
    press(window, keys("cmd-shift-z", "ctrl-shift-z"), cx);
    wait_words(NOT_SAVED, cx);
    assert_eq!(huts(&file), 1, "nobody saved yet");
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_words("herd.bsn is saved.", cx);
    wait_without(NOT_SAVED, cx);
    assert_eq!(huts(&file), 2);

    click("bar-undo", cx);
    wait_words(NOT_SAVED, cx);
    click("bar-save", cx);
    wait_without(NOT_SAVED, cx);
    assert_eq!(huts(&file), 1);
    click("bar-redo", cx);
    wait_words(NOT_SAVED, cx);
}

#[gpui_kit::test]
fn undo_in_a_text_leaves_the_scene_alone(cx: &mut TestAppContext) {
    let (_desk, _file, window) = with_work(cx);
    let search = look(window, cx, |window| {
        let fields = window.find_all_by_role(Role::TextInput);
        fields.first().map(|field| field.bounds().center())
    });
    click_at(window, search.flatten().unwrap(), cx);
    press(window, "h", cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(NOT_SAVED, cx);
    // The button is about the scene also now.
    click("bar-undo", cx);
    wait_without(NOT_SAVED, cx);
}

/// The save would throw away what the other program made, so the person decides.
#[gpui_kit::test]
fn a_file_that_changed_outside_asks_and_nothing_gets_lost(cx: &mut TestAppContext) {
    let (_desk, file, window) = with_work(cx);
    let place = |cx: &mut TestAppContext| look(window, cx, |window| window.find("view").bounds());
    let before = place(cx).unwrap();
    fs::write(&file, TREE).unwrap();
    wait_words("Another program changed the file of herd.bsn", cx);
    assert_eq!(place(cx).unwrap(), before, "the line moves nothing");
    press(window, keys("cmd-s", "ctrl-s"), cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), TREE);
    click("take-file", cx);
    wait_without("Another program changed", cx);
    wait_without(NOT_SAVED, cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(NOT_SAVED, cx);
    // The file still has what the other program made, so the question comes again before a save.
    wait_words("Another program changed the file of herd.bsn", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    act(window, "scene::SaveAll", cx);
    wait_words("Another program changed the file of herd.bsn", cx);
    // The button rests while the refused saves are on their way.
    wait_for("the end of the saves", cx, |window| {
        let save = window.find_all("save-again");
        save.iter().any(|it| it.disabled() != Some(true))
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), TREE);
    click("save-again", cx);
    wait_without(NOT_SAVED, cx);
    assert_eq!(huts(&file), 2);

    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(NOT_SAVED, cx);
    fs::write(&file, TREE).unwrap();
    wait_words("Another program changed the file of herd.bsn", cx);
    click("save-again", cx);
    wait_without("Another program changed", cx);
    wait_without(NOT_SAVED, cx);
    assert!(!fs::read_to_string(&file).unwrap().contains("#Tree"));
}
