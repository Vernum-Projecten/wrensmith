// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Unsaved work when another folder takes the place of an open project.

use gpui_kit::test::ElementSnapshot;
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;
use wrensmith_scene::file::Recovery;

use super::inspector::{self, type_in};
use super::kept::keep_work;
use super::unsaved::is_above;
use super::*;
use crate::another_folder::{has, rename, replace, wait_question};

const NOT_SAVED: &str = "herd.bsn, Not saved yet";

/// Opens a project with two scenes that have work.
fn open_two(cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["herd.bsn", "other.bsn"]);
    let game = ProjectRoot::open(&folder).unwrap();
    for scene in ["herd.bsn", "other.bsn"] {
        keep_work(&desk, &folder, scene, identity(&game));
    }
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    for scene in ["other.bsn", "herd.bsn"] {
        let row = format!("{scene}, Not saved yet");
        wait_words(&row, cx);
        choose(&row, window, cx);
        wait_for("the picture", cx, draws(scene));
    }
    (desk, folder, window)
}

fn put_another_in_its_place(
    desk: &Desk,
    folder: &Path,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    replace(desk, folder);
    write(&folder.join("assets/herd.bsn"), "#Theirs\n").unwrap();
    activate(window, cx);
    wait_question(cx);
    wait_words("Your work is still here", cx);
}

/// Does both.
fn replaced(cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder, window) = open_two(cx);
    put_another_in_its_place(&desk, &folder, window, cx);
    (desk, folder, window)
}

/// Answers the window of the system for the first scene without a copy.
fn save_to(file: Option<PathBuf>, cx: &mut TestAppContext) {
    click("save-copy", cx);
    wait_so("the window of the system", cx, |cx| {
        cx.did_prompt_for_new_path()
    });
    cx.simulate_new_path_selection(|_| file);
}

fn huts(file: &Path) -> usize {
    let text = fs::read_to_string(file).unwrap();
    text.matches("#Hut").count()
}

/// The folder of before is somewhere else or gone, and the new one belongs to somebody else.
#[gpui_kit::test]
fn work_of_a_folder_that_was_replaced_can_be_saved_elsewhere(cx: &mut TestAppContext) {
    let (desk, folder, window) = replaced(cx);
    let buttons = |cx: &mut TestAppContext| {
        look(window, cx, |window| window.find_all("save-copy").len()).unwrap()
    };
    assert_eq!(buttons(cx), 2);
    wait_words("Wrensmith keeps this work too", cx);

    // Enter saves, because the focus is on the first scene. The person closes the window of the system again.
    press(window, "enter", cx);
    wait_so("the window of the system", cx, |cx| {
        cx.did_prompt_for_new_path()
    });
    press(window, "escape", cx);
    assert!(has("look-at-folder", window, cx), "a place is being chosen");
    cx.simulate_new_path_selection(|_| None);
    // A file stands where a folder has to be.
    let (herd, other) = (desk.path("herd.bsn"), desk.path("other.bsn"));
    write(&herd, "old").unwrap();
    save_to(Some(herd.join("herd.bsn")), cx);
    wait_words("The copy could not be saved.", cx);
    assert_eq!(buttons(cx), 2);
    save_to(Some(herd.clone()), cx);
    wait_so("the first copy", cx, |cx| buttons(cx) == 1);
    save_to(Some(herd.clone()), cx);
    wait_words("This file has the copy of another scene already.", cx);
    save_to(Some(other.clone()), cx);
    wait_words("Everything is safe now.", cx);
    assert_eq!((huts(&herd), huts(&other)), (2, 2));
    assert_eq!(buttons(cx), 0);

    // Nothing of the new folder was read or written for it.
    let theirs = fs::read_to_string(folder.join("assets/herd.bsn")).unwrap();
    assert_eq!(theirs, "#Theirs\n");
    assert!(!all_words(cx).iter().any(|it| it.contains("Theirs")));
    assert_eq!(starts(&desk).len(), 1);
    // Now the focus is on the way on.
    press(window, "enter", cx);
    wait_words("Another project is in this folder now", cx);
}

/// With the largest text in the smallest window. Enter never presses a button that nobody sees.
#[gpui_kit::test]
fn the_button_for_enter_is_in_sight_when_a_folder_was_replaced(cx: &mut TestAppContext) {
    let (desk, folder, window) = open_two(cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    put_another_in_its_place(&desk, &folder, window, cx);
    for (place, name) in ["a.bsn", "b.bsn"].into_iter().enumerate() {
        wait_so("the scene with the button", cx, |cx| {
            is_above("close-project", ("unsaved", place), window, cx)
        });
        let has_focus = look(window, cx, |window| {
            let all = window.find_all("save-copy");
            all.first().and_then(ElementSnapshot::focused)
        });
        assert_eq!(has_focus, Some(Some(true)));
        // The keyboard reaches the beginning too, and Enter still saves from there.
        for _ in 0..4 {
            press(window, "pageup", cx);
        }
        assert!(is_above("close-project", ("what", 0_usize), window, cx));
        press(window, "enter", cx);
        wait_so("the window of the system", cx, |cx| {
            cx.did_prompt_for_new_path()
        });
        let file = desk.path(name);
        cx.simulate_new_path_selection(|_| Some(file.clone()));
        wait_words(&format!("{name}."), cx);
    }
    wait_words("Everything is safe now.", cx);
    // Those words stand between these two.
    wait_so("the words", cx, |cx| {
        is_above("close-project", "your-work", window, cx)
            && is_above("close-project", ("unsaved", 0_usize), window, cx)
    });
}

/// The question before something closes knows nothing any more when the folder is another one. It closes nothing then.
#[gpui_kit::test]
fn a_folder_that_is_replaced_in_another_question_loses_no_work(cx: &mut TestAppContext) {
    let (desk, folder, window) = open_two(cx);
    for scene in ["herd.bsn", "other.bsn"] {
        fs::write(folder.join("assets").join(scene), "#Tree\n").unwrap();
    }
    wait_words("Another program changed the file of herd.bsn", cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("unsaved-question", cx);
    click("save-and-close", cx);
    wait_words("Not everything was saved, so nothing closed.", cx);
    click("save-copy", cx);
    wait_so("the window of the system", cx, |cx| {
        cx.did_prompt_for_new_path()
    });
    put_another_in_its_place(&desk, &folder, window, cx);
    assert!(!has("unsaved-question", window, cx));
    let late = desk.path("late.bsn");
    cx.simulate_new_path_selection(|_| Some(late.clone()));
    for _ in 0..20 {
        step(cx);
    }
    assert!(!late.exists());
    assert!(has("folder-question", window, cx), "the window stays");

    // The work is in the question about the folder.
    for name in ["a.bsn", "b.bsn"] {
        let file = desk.path(name);
        save_to(Some(file.clone()), cx);
        wait_words(&format!("{name}."), cx);
        assert_eq!(huts(&file), 2);
    }
    wait_words("Everything is safe now.", cx);
}

/// The person closes the question, and their own folder has another name since.
#[gpui_kit::test]
fn work_of_a_folder_that_moved_is_in_its_new_place(cx: &mut TestAppContext) {
    let (_desk, folder, _) = replaced(cx);
    wait_words("Wrensmith keeps this work too", cx);
    click("close-project", cx);
    wait_id("projects", cx);
    let moved = folder.with_file_name("moved");
    let window = open_and_trust(&moved, cx);
    wait_words(NOT_SAVED, cx);
    choose(NOT_SAVED, window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_so("the save", cx, |_| {
        huts(&moved.join("assets/herd.bsn")) == 2
    });
    let theirs = fs::read_to_string(folder.join("assets/herd.bsn")).unwrap();
    assert_eq!(theirs, "#Theirs\n");
}

/// Nobody pressed Enter, and the disk of the app takes nothing. The copy is the only way out then.
#[gpui_kit::test]
fn a_value_that_is_still_typed_goes_into_the_copy(cx: &mut TestAppContext) {
    let (desk, file, window) = inspector::open("valued.bsn", cx);
    // A file is in the way of the folder.
    write(&Recovery::folder(&desk.folders().unwrap()), "").unwrap();
    type_in("Position X", "7", window, cx);
    let folder = file.ancestors().nth(2).unwrap();
    replace(&desk, folder);
    activate(window, cx);
    wait_question(cx);
    wait_words("Wrensmith could not keep this work for later", cx);
    let copy = desk.path("copy.bsn");
    save_to(Some(copy.clone()), cx);
    wait_words("Everything is safe now.", cx);
    let text = fs::read_to_string(&copy).unwrap();
    assert!(text.contains("x: 7.0"), "{text}");
    assert!(
        !all_words(cx)
            .iter()
            .any(|it| it.contains("could not keep this work"))
    );
}

fn project_windows(cx: &mut TestAppContext) -> usize {
    let windows = cx.windows().into_iter();
    windows.filter(|window| has("project", *window, cx)).count()
}

fn show_game(window: AnyWindowHandle, cx: &mut TestAppContext) {
    let tab = serde_json::json!({ "tab": "game" });
    act_with(window, "panel::Open", tab, cx);
}

/// Opens the folder of a project from the window of another one, or of itself at its old place.
fn open_at(folder: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) {
    act(window, "wrensmith::OpenProject", cx);
    choose_in_the_dialog(folder, cx);
    click("trust", cx);
}

/// The person moved the folder while it was open, and opens it at its new place. It is the same project, and one file
/// has its kept work, so two windows would take it from each other.
#[gpui_kit::test]
fn a_project_that_opens_at_its_new_place_has_one_window(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn", "other.bsn"]);
    let game = ProjectRoot::open(&folder).unwrap();
    keep_work(&desk, &folder, "herd.bsn", identity(&game));
    start(&desk, cx);
    let old = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    wait_words(NOT_SAVED, cx);
    choose(NOT_SAVED, old, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    // The newest edit is not in the file with the kept work yet.
    press(old, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
    press(old, "enter", cx);
    // The kept work can be undone already, so only the selection says that the edit came.
    wait_so("the edit", cx, |_| {
        fs::read_to_string(desk.path("programs/selected")).is_ok_and(|it| it.contains("Things"))
    });
    let moved = folder.with_file_name("moved");
    rename(&folder, &moved);
    open_at(&moved, old, cx);
    // The clock of a test can be faster than the disk. Then the old window asks, and says that nothing is lost.
    wait_so("the end of the old window", cx, |cx| {
        let asks = cx.windows().contains(&old) && has("folder-question", old, cx);
        if asks
            && all_words(cx)
                .iter()
                .any(|it| it.starts_with("Nothing of its work is lost"))
        {
            click("close-project", cx);
        }
        !cx.windows().contains(&old)
    });
    let new = wait_words(NOT_SAVED, cx);
    assert_ne!(new, old);
    assert_eq!(project_windows(cx), 1);
    choose(NOT_SAVED, new, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    press(new, keys("cmd-s", "ctrl-s"), cx);
    let file = moved.join("assets/herd.bsn");
    wait_so("the save", cx, |_| huts(&file) == 2);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.matches('#').count() > 2, "the newest edit too: {text}");
}

/// The same with a disk of the app that takes nothing. The old window stays until the person decided.
#[gpui_kit::test]
fn work_that_cannot_go_along_keeps_the_old_window(cx: &mut TestAppContext) {
    let (desk, file, old) = inspector::open("valued.bsn", cx);
    write(&Recovery::folder(&desk.folders().unwrap()), "").unwrap();
    show_game(old, cx);
    wait_work("The game is built", cx);
    go_to("valued.bsn", old, cx);
    wait_id("parts", cx);
    type_in("Position X", "7", old, cx);
    let folder = file.ancestors().nth(2).unwrap();
    let moved = folder.with_file_name("moved");
    rename(folder, &moved);
    open_at(&moved, old, cx);
    wait_words("Some of its work could not go along.", cx);
    assert!(has("save-copy", old, cx));
    let copy = desk.path("copy.bsn");
    save_to(Some(copy.clone()), cx);
    wait_words("Everything is safe now.", cx);
    assert!(fs::read_to_string(&copy).unwrap().contains("x: 7.0"));
    click("close-project", cx);
    wait_so("the end of the old window", cx, |cx| {
        !cx.windows().contains(&old)
    });
}

/// One key must not cost work that is nowhere else.
#[gpui_kit::test]
fn nobody_loses_work_that_could_not_be_kept_with_one_key(cx: &mut TestAppContext) {
    let (desk, file, window) = inspector::open("valued.bsn", cx);
    write(&Recovery::folder(&desk.folders().unwrap()), "").unwrap();
    type_in("Position X", "7", window, cx);
    let folder = file.ancestors().nth(2).unwrap();
    replace(&desk, folder);
    activate(window, cx);
    wait_question(cx);
    wait_words("Wrensmith could not keep this work for later", cx);
    press(window, "escape", cx);
    wait_words(
        "Save a copy of your work first, or close without saving.",
        cx,
    );
    for action in ["wrensmith::Quit", "wrensmith::CloseProject"] {
        act(window, action, cx);
        for _ in 0..20 {
            step(cx);
        }
        assert!(has("save-copy", window, cx), "{action}");
    }
    click("look-at-folder", cx);
    assert!(has("save-copy", window, cx), "the button is off");
    wait_words("Close without saving", cx);
    click("close-project", cx);
    wait_id("projects", cx);
}

/// The folder is still the same, so only what could not be kept is named.
#[gpui_kit::test]
fn work_that_could_not_be_kept_is_named_when_the_programs_changed(cx: &mut TestAppContext) {
    for is_kept in [true, false] {
        let mut app = cx.new_app();
        let cx = &mut app;
        let (desk, file, window) = inspector::open("valued.bsn", cx);
        if !is_kept {
            write(&Recovery::folder(&desk.folders().unwrap()), "").unwrap();
        }
        type_in("Position X", "7", window, cx);
        let folder = file.ancestors().nth(2).unwrap();
        write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
        activate(window, cx);
        wait_words("have changed since you trusted it. Look at them", cx);
        if is_kept {
            // The clock of a test is faster than a disk, and then the question comes before its answer.
            if has("save-copy", window, cx) {
                wait_words("Wrensmith keeps this work too", cx);
            }
        } else {
            wait_words("Wrensmith could not keep this work for later", cx);
            let copy = desk.path("copy.bsn");
            save_to(Some(copy.clone()), cx);
            wait_words("Everything is safe now.", cx);
            assert!(fs::read_to_string(&copy).unwrap().contains("x: 7.0"));
        }
        click("look-at-folder", cx);
        wait_words("The programs that this project can start have changed", cx);
        cx.quit();
    }
}

/// The person wanted it, so a question comes only when their work would be gone.
#[gpui_kit::test]
fn who_stops_trusting_is_asked_about_work_that_could_not_be_kept(cx: &mut TestAppContext) {
    for is_kept in [true, false] {
        let mut app = cx.new_app();
        let cx = &mut app;
        let (desk, _, window) = inspector::open("valued.bsn", cx);
        if !is_kept {
            write(&Recovery::folder(&desk.folders().unwrap()), "").unwrap();
        }
        type_in("Position X", "7", window, cx);
        act(window, "wrensmith::StopTrusting", cx);
        wait_words("This project is not trusted", cx);
        if is_kept {
            for _ in 0..40 {
                step(cx);
            }
            assert!(!has("folder-question", window, cx));
        } else {
            wait_words("Wrensmith could not keep this work for later", cx);
            let copy = desk.path("copy.bsn");
            save_to(Some(copy.clone()), cx);
            wait_words("Everything is safe now.", cx);
            assert!(fs::read_to_string(&copy).unwrap().contains("x: 7.0"));
        }
        cx.quit();
    }
}

/// The place answers only when another program writes to the pipe, as a disk that hangs.
#[cfg(unix)]
#[expect(clippy::disallowed_types, reason = "the test needs a real pipe")]
#[gpui_kit::test]
fn a_copy_that_hangs_leaves_the_choice_of_another_place(cx: &mut TestAppContext) {
    let (desk, _, window) = replaced(cx);
    let (herd, other) = (desk.path("herd.bsn"), desk.path("other.bsn"));
    let pipe = desk.path("pipe.bsn");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    save_to(Some(herd), cx);
    wait_so("the first copy", cx, |cx| {
        look(window, cx, |window| window.find_all("save-copy").len()) == Some(1)
    });
    save_to(Some(pipe.clone()), cx);
    wait_words("Saving", cx);
    save_to(Some(other.clone()), cx);
    wait_words("Everything is safe now.", cx);
    assert_eq!(huts(&other), 2);
    // Lets the thread go that still waits for the pipe.
    drop(fs::File::options().write(true).open(&pipe).unwrap());
}
