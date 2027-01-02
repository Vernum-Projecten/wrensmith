// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The bar and the window about a scene that another program changed too (SAV-4).

use std::cell::Cell;
use std::thread;

use gpui_kit::test::TestEventExt;
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;
use wrensmith_scene::file::{InProject, Recovery, SceneName};
use wrensmith_scene::{Author, Command, Edit, OpenScene};

use super::kept::{bounds, focus_with_keys};
use super::*;
use crate::desk::{LONG, wait_until};

/// The hut and the tower, with their sizes.
fn scene(hut: u8, tower: u8) -> String {
    format!("#Hut\nvillage::Size({hut})\n--\n#Tower\nvillage::Size({tower})\n")
}

/// Opens scenes in which the person made the hut 2 large, and returns the folder with them.
fn with_work(names: &[&str], cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(names);
    for name in names {
        let path = format!("assets/{name}");
        fs::write(folder.join(&path), scene(1, 1)).unwrap();
        let mut open = OpenScene::from_file(&scene(1, 1)).unwrap();
        let hut = *open.document().all_things().first().unwrap();
        let edit = Edit::SetValue {
            things: vec![hut],
            part: "village::Size".to_owned(),
            field: "0".parse().unwrap(),
            value: "2".to_owned(),
        };
        open.run(&Command::new(Author::Person, vec![edit])).unwrap();
        let game = ProjectRoot::open(&folder).unwrap();
        let place = game.resolve(&path).unwrap();
        let own = identity(&game).map(|project| InProject { project, path });
        let name = SceneName::new(place.absolute().display().to_string(), own);
        let kept = Recovery::folder(&desk.folders().unwrap());
        Recovery::of(&open, &name).save(&kept).unwrap();
    }
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    for name in names {
        let row = format!("{name}, Not saved yet");
        wait_words(&row, cx);
        choose(&row, window, cx);
        wait_for("the picture", cx, draws(name));
    }
    (desk, folder.join("assets"), window)
}

/// The same with one scene, of which another program has made this. Returns its file.
fn both_changed(file: &str, cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, assets, window) = with_work(&["herd.bsn"], cx);
    let path = assets.join("herd.bsn");
    fs::write(&path, file).unwrap();
    wait_id("file-changed", cx);
    (desk, path, window)
}

fn is_there(id: &'static str, cx: &mut TestAppContext) -> bool {
    let windows = cx.windows();
    let mut all = windows.into_iter();
    all.any(|window| look(window, cx, |window| window.try_find(id).is_some()) == Some(true))
}

fn wait_until_gone(id: &'static str, cx: &mut TestAppContext) {
    wait_so(id, cx, |cx| !is_there(id, cx));
}

fn wait_until_on(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    wait_so(id, cx, |cx| {
        let is_on = |window: &Window| {
            window
                .try_find(id)
                .is_some_and(|it| it.disabled() != Some(true))
        };
        look(window, cx, is_on) == Some(true)
    });
}

#[gpui_kit::test]
fn the_bar_keeps_both_in_one_step_and_undo_asks_again(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(1, 5), cx);
    wait_until_on("keep-both-in-line", window, cx);
    click("keep-both-in-line", cx);
    wait_until_gone("file-changed", cx);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        scene(1, 5),
        "nobody saved yet"
    );
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_id("file-changed", cx);
    wait_until_on("keep-both-in-line", window, cx);
    click("keep-both-in-line", cx);
    wait_until_gone("file-changed", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_words("herd.bsn is saved.", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), scene(2, 5));
}

#[gpui_kit::test]
fn the_window_says_what_changed_and_keeps_both(cx: &mut TestAppContext) {
    let (_desk, _file, window) = both_changed(&scene(1, 5), cx);
    wait_until_on("keep-both-in-line", window, cx);
    focus_with_keys("compare-file", "tab", window, cx);
    press(window, "enter", cx);
    wait_words("Hut: Size changed", cx);
    wait_words("Tower: Size changed", cx);
    let has_focus = |window: &Window| window.find("keep-both").focused();
    assert_eq!(look(window, cx, has_focus), Some(Some(true)));
    press(window, "escape", cx);
    wait_until_gone("compare", cx);
    let has_focus = |window: &Window| window.find("compare-file").focused();
    assert_eq!(
        look(window, cx, has_focus),
        Some(Some(true)),
        "where the person was"
    );
    press(window, "enter", cx);
    wait_id("compare", cx);
    press(window, "enter", cx);
    wait_until_gone("compare", cx);
    wait_until_gone("file-changed", cx);
}

/// In the smallest window with large text, with the keyboard alone.
#[gpui_kit::test]
fn a_person_chooses_with_the_keyboard_before_anything_is_joined(cx: &mut TestAppContext) {
    let (desk, file, window) = both_changed(&scene(5, 1), cx);
    wait_so("the choices", cx, |cx| !is_there("keep-both-in-line", cx));
    assert!(is_there("take-file", cx));
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    wait_until_gone("take-file", cx);
    size_text(200, &desk, window, cx);
    read(cx);
    focus_with_keys("compare-file", "tab", window, cx);
    press(window, "enter", cx);
    wait_words("1 left to choose", cx);
    read(cx);
    let (choice, words) = (
        bounds(("clash", 0_usize), window, cx),
        bounds("compare", window, cx),
    );
    assert!(choice.bottom() <= words.bottom(), "{choice:?} {words:?}");
    let is_off = |window: &Window| window.find("keep-both").disabled();
    assert_eq!(look(window, cx, is_off), Some(Some(true)));
    assert_eq!(
        look(window, cx, |window| window.try_find("cancel").is_some()),
        Some(false)
    );

    let left = bounds("choices-left", window, cx);
    assert!(
        left.bottom() <= words.top(),
        "it does not scroll: {left:?} {words:?}"
    );

    // The first Tab goes to the choices, and the arrows choose.
    press(window, "tab", cx);
    press(window, "right", cx);
    wait_words("Chosen", cx);
    let after = bounds(("clash", 0_usize), window, cx);
    assert_eq!(after, choice, "a choice moves nothing");
    press(window, "left", cx);
    wait_until_on("keep-both", window, cx);
    focus_with_keys("keep-both", "tab", window, cx);
    press(window, "enter", cx);
    wait_until_gone("file-changed", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_words("herd.bsn is saved.", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), scene(2, 1));
}

/// The file changes once more while the person looks. What they chose was about another value.
#[gpui_kit::test]
fn a_choice_goes_when_what_it_was_about_changes(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(5, 1), cx);
    wait_id("compare-file", cx);
    click("compare-file", cx);
    wait_id("yours", cx);
    click("yours", cx);
    wait_words("Chosen", cx);
    fs::write(&file, scene(7, 1)).unwrap();
    wait_words("Choose one", cx);
    wait_words("In the file, 7", cx);
    click("use-the-file", cx);
    wait_until_gone("compare", cx);
    wait_until_gone("file-changed", cx);
    assert_eq!(
        look(window, cx, |window| window.try_find("compare").is_some()),
        Some(false)
    );
}

/// Each tab has its own comparison, and the choice in one is none in the other.
#[gpui_kit::test]
fn two_scenes_have_their_own_comparison(cx: &mut TestAppContext) {
    let (_desk, assets, window) = with_work(&["herd.bsn", "island.bsn"], cx);
    fs::write(assets.join("herd.bsn"), scene(5, 1)).unwrap();
    fs::write(assets.join("island.bsn"), scene(6, 1)).unwrap();
    wait_id("file-changed", cx);
    click("compare-file", cx);
    wait_words("In the file, 6", cx);
    click("yours", cx);
    wait_until_on("keep-both", window, cx);
    click("keep-both", cx);
    wait_until_gone("file-changed", cx);

    choose("herd.bsn, Not saved yet", window, cx);
    wait_id("file-changed", cx);
    click("compare-file", cx);
    wait_words("In the file, 5", cx);
    wait_words("1 left to choose", cx);
    click("use-the-file", cx);
    wait_until_gone("file-changed", cx);
    assert_eq!(
        fs::read_to_string(assets.join("island.bsn")).unwrap(),
        scene(6, 1)
    );
}

#[gpui_kit::test]
fn a_project_closes_while_the_window_is_open(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(5, 1), cx);
    click("compare-file", cx);
    wait_words("1 left to choose", cx);
    let mut visual = VisualTestContext::from_window(window, cx);
    assert!(!visual.simulate_close(), "it asks about the unsaved work");
    click("close-without-saving", cx);
    wait_so("the start screen", cx, |cx| {
        !is_there("project", cx) && !is_there("compare", cx)
    });
    assert_eq!(fs::read_to_string(&file).unwrap(), scene(5, 1));
}

/// Deletes a thing of the scene, and gives no time to the clock. The comparison in the bar is then an old one.
fn delete(thing: &str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    let tree = serde_json::json!({ "tab": "scene" });
    act_with(window, "panel::Open", tree, cx);
    let has_row = |window: &Window| {
        let rows = window.find_all_by_role(Role::TreeItem);
        rows.iter().any(|row| row.label() == Some(thing))
    };
    wait_for("the thing", cx, has_row);
    tree::click_row(thing, Modifiers::default(), window, cx);
    wait_until_on("keep-both-in-line", window, cx);
    press(window, "delete", cx);
    let is_gone = wait_until(
        LONG,
        || cx.run_until_parked(),
        || look(window, &mut cx.clone(), has_row) == Some(false),
    );
    assert!(is_gone, "{thing} is still there");
}

/// The bar offers it from before the last edit, and that edit is not lost.
#[gpui_kit::test]
fn keeping_both_right_after_an_edit_takes_the_edit_along(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(1, 5), cx);
    delete("Hut", window, cx);
    click("keep-both-in-line", cx);
    wait_until_gone("file-changed", cx);
    assert!(!is_there("compare", cx), "there was nothing to choose");
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_words("herd.bsn is saved.", cx);
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.trim(), "#Tower\nvillage::Size(5)");
}

#[gpui_kit::test]
fn keeping_both_right_after_an_edit_asks_when_both_changed_the_same(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(1, 5), cx);
    delete("Tower", window, cx);
    click("keep-both-in-line", cx);
    wait_words("1 left to choose", cx);
    assert!(is_there("file-changed", cx), "nothing is joined yet");
    assert_eq!(fs::read_to_string(&file).unwrap(), scene(1, 5));
}

#[gpui_kit::test]
fn a_closed_comparison_waits_for_a_pause_of_the_person(cx: &mut TestAppContext) {
    let (_desk, _file, window) = both_changed(&scene(1, 5), cx);
    delete("Tower", window, cx);
    cx.executor().advance_clock(Duration::from_millis(500));
    // Long enough for an answer, if somebody asked.
    for _ in 0..20 {
        cx.run_until_parked();
        thread::sleep(Duration::from_millis(10));
    }
    assert!(is_there("keep-both-in-line", cx), "it compared too early");
    // Both changed the tower, so the bar can only say so after it compared again.
    wait_until_gone("keep-both-in-line", cx);
}

/// The file changes once more right before the person presses. Nobody saw that one.
#[gpui_kit::test]
fn saving_over_the_file_replaces_only_what_the_bar_is_about(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(1, 5), cx);
    wait_until_on("keep-both-in-line", window, cx);
    fs::write(&file, scene(1, 7)).unwrap();
    click("save-again", cx);
    wait_id("compare", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), scene(1, 7));
    wait_until_on("save-over", window, cx);
    click("save-over", cx);
    wait_words("herd.bsn is saved.", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), scene(2, 1));
}

#[gpui_kit::test]
fn the_window_takes_one_answer_at_a_time(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(5, 1), cx);
    click("compare-file", cx);
    wait_words("1 left to choose", cx);
    activate(window, cx);
    read(cx);
    press_at_once("use-the-file", window, cx);
    // No task ran since, so the answer is still on its way.
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        for id in ["use-the-file", "save-over", "keep-both"] {
            assert_eq!(window.find(id).disabled(), Some(true), "{id}");
        }
    })
    .unwrap();
    wait_until_gone("file-changed", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), scene(5, 1));
}

/// Presses a button, and lets no task run. What the press asks for has no answer yet.
fn press_at_once(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) {
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        let place = window.find(id).bounds().center();
        window.pointer_down(place, MouseButton::Left, cx);
        window.pointer_up(place, MouseButton::Left, cx);
    })
    .unwrap();
}

/// The person knows their own edit, so nothing is asked.
#[gpui_kit::test]
fn saving_over_the_file_right_after_an_edit_asks_nothing(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(1, 5), cx);
    delete("Hut", window, cx);
    press_at_once("save-again", window, cx);
    wait_words("herd.bsn is saved.", cx);
    assert!(
        !is_there("compare", cx),
        "only the person changed something"
    );
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.trim(), "#Tower\nvillage::Size(1)");
}

#[gpui_kit::test]
fn of_two_presses_the_last_one_counts(cx: &mut TestAppContext) {
    let (_desk, file, window) = both_changed(&scene(1, 5), cx);
    delete("Hut", window, cx);
    press_at_once("keep-both-in-line", window, cx);
    press_at_once("save-again", window, cx);
    wait_words("herd.bsn is saved.", cx);
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.trim(), "#Tower\nvillage::Size(1)", "the file had 5");
}

#[gpui_kit::test]
fn nothing_replaces_the_file_before_the_first_comparison(cx: &mut TestAppContext) {
    let (_desk, assets, window) = with_work(&["herd.bsn"], cx);
    // Comparing so many takes longer than the first picture with the bar.
    let sheep = (0..3000).map(|at| format!("--\n#Sheep{at}\n"));
    let sheep = sheep.collect::<Vec<_>>().concat();
    fs::write(assets.join("herd.bsn"), scene(1, 5) + &sheep).unwrap();
    let is_off = |window: &Window, id: &'static str| {
        let button = window.try_find(id);
        button.map(|button| button.disabled() == Some(true))
    };
    let was_off = Cell::new(false);
    wait_so("the comparison", cx, |cx| {
        let seen = look(window, cx, |window| {
            (
                is_off(window, "keep-both-in-line"),
                is_off(window, "save-again"),
            )
        });
        let (keep, save) = seen.unwrap();
        assert_eq!(keep, save);
        was_off.set(was_off.get() || save == Some(true));
        save == Some(false)
    });
    assert!(was_off.get(), "it was on from the start");
}
