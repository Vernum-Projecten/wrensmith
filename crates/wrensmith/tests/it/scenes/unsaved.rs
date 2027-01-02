// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The question before unsaved work goes.

use std::sync::Arc;

use gpui_kit::test::{TestEventExt, TestQueryExt};
use gpui_kit::{Bounds, ElementId, Pixels};
use wrensmith::theme::{Brightness, Contrast, look as look_of};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;

use super::kept::{keep_work, wait_without};
use super::*;
use crate::after_update::{begin, list};
use crate::stand_in::{StandIn, ready};

const NOT_SAVED: &str = "herd.bsn, Not saved yet";

/// A computer with a game whose scene has one edit that no file has.
fn with_work() -> (Desk, PathBuf) {
    let (desk, folder) = prepare(&["herd.bsn", "other.bsn"]);
    let game = ProjectRoot::open(&folder).unwrap();
    keep_work(&desk, &folder, "herd.bsn", identity(&game));
    (desk, folder)
}

fn open_it(folder: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
    let window = open_and_trust(folder, cx);
    wait_words(NOT_SAVED, cx);
    choose(NOT_SAVED, window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    wait_words("● herd.bsn", cx);
    window
}

fn is_asked(cx: &mut TestAppContext) -> bool {
    let windows = cx.windows();
    windows.into_iter().any(|window| {
        look(window, cx, |window| {
            window.try_find("unsaved-question").is_some()
        }) == Some(true)
    })
}

fn wait_for_the_end_of_the_question(cx: &mut TestAppContext) {
    wait_so("the end of the question", cx, |cx| !is_asked(cx));
}

fn huts(folder: &Path) -> usize {
    let text = fs::read_to_string(folder.join("assets/herd.bsn")).unwrap();
    text.matches("#Hut").count()
}

#[gpui_kit::test]
fn a_tab_closes_only_when_its_work_is_safe_or_given_up(cx: &mut TestAppContext) {
    let (desk, folder) = with_work();
    start(&desk, cx);
    let window = open_it(&folder, cx);
    for ways in ["escape", "stay"] {
        // The x and a middle click ask in the same way as the command.
        let cross = look(window, cx, |window| {
            window.find_by_label("Close herd.bsn").bounds().center()
        });
        let cross = cross.unwrap();
        if ways == "escape" {
            click_at(window, cross, cx);
        } else {
            cx.update_window(window, |_, window, cx| {
                let tab = cross - point(px(40.), px(0.));
                window.pointer_down(tab, MouseButton::Middle, cx);
                window.pointer_up(tab, MouseButton::Middle, cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        wait_id("unsaved-question", cx);
        if ways == "escape" {
            press(window, ways, cx);
        } else {
            click("stay", cx);
        }
        wait_for_the_end_of_the_question(cx);
        wait_words("3D view of herd.bsn", cx);
        wait_words(NOT_SAVED, cx);
    }
    // The button with the focus saves.
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
    press(window, "enter", cx);
    wait_without("3D view of herd.bsn", cx);
    wait_without(NOT_SAVED, cx);
    assert_eq!(huts(&folder), 2);

    choose("herd.bsn", window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    press(window, keys("cmd-shift-a", "ctrl-shift-a"), cx);
    wait_id("add", cx);
    press(window, "enter", cx);
    wait_words(NOT_SAVED, cx);
    act(window, "panel::CloseTab", cx);
    click("close-without-saving", cx);
    wait_without("3D view of herd.bsn", cx);
    wait_without(NOT_SAVED, cx);
    // The work is gone for good, and does not come back with the scene.
    choose("herd.bsn", window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    wait_without(NOT_SAVED, cx);
    assert_eq!(huts(&folder), 2);
}

/// Another program changed the file, so nobody knows which one counts.
#[gpui_kit::test]
fn a_save_that_fails_closes_nothing_and_says_why(cx: &mut TestAppContext) {
    let (desk, folder) = with_work();
    start(&desk, cx);
    let window = open_it(&folder, cx);
    fs::write(folder.join("assets/herd.bsn"), "#Tree\n").unwrap();
    wait_words("Another program changed the file of herd.bsn", cx);
    act(window, "wrensmith::CloseProject", cx);
    click("save-and-close", cx);
    wait_words("Not everything was saved, so nothing closed.", cx);
    wait_words("Another program changed its file. Choose Cancel", cx);
    press(window, "escape", cx);
    wait_for_the_end_of_the_question(cx);
    wait_words("3D view of herd.bsn", cx);
    click("save-again", cx);
    wait_without(NOT_SAVED, cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    assert_eq!(huts(&folder), 2);
}

/// The place of the scene takes nothing now, so the work goes somewhere else. Nothing closes before the person says so.
#[gpui_kit::test]
fn work_that_cannot_be_saved_goes_into_a_copy(cx: &mut TestAppContext) {
    let (desk, folder) = with_work();
    start(&desk, cx);
    let window = open_it(&folder, cx);
    fs::write(folder.join("assets/herd.bsn"), "#Tree\n").unwrap();
    wait_words("Another program changed the file of herd.bsn", cx);
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
    assert_eq!(
        look(window, cx, |it| it.find_all("save-copy").len()),
        Some(0)
    );
    click("save-and-close", cx);
    // The person closes the window of the system again.
    click("save-copy", cx);
    wait_so("the window of the system", cx, |cx| {
        cx.did_prompt_for_new_path()
    });
    cx.simulate_new_path_selection(|_| None);
    wait_words("Another program changed its file.", cx);

    // A file stands where a folder has to be.
    let copy = desk.path("copy.bsn");
    write(&copy, "old").unwrap();
    for (file, says) in [
        (copy.join("herd.bsn"), "The copy could not be saved."),
        (copy.clone(), "Everything is safe now."),
    ] {
        click("save-copy", cx);
        wait_so("the window of the system", cx, |cx| {
            cx.did_prompt_for_new_path()
        });
        cx.simulate_new_path_selection(|_| Some(file));
        wait_words(says, cx);
    }
    wait_words("The file in the project is as it was.", cx);
    assert_eq!(
        fs::read_to_string(&copy).unwrap().matches("#Hut").count(),
        2
    );
    wait_words("3D view of herd.bsn", cx);
    click("go-on", cx);
    wait_without("3D view of herd.bsn", cx);
    wait_without(NOT_SAVED, cx);
    assert_eq!(huts(&folder), 0);
}

/// With its work in a copy, only the file of the scene goes to the trash. What goes is in sight before Enter does it, also
/// with the largest text in the smallest window.
#[gpui_kit::test]
fn a_deleted_scene_with_a_copy_says_what_goes(cx: &mut TestAppContext) {
    let (desk, folder) = with_work();
    fs::create_dir_all(desk.path("trash")).unwrap();
    start(&desk, cx);
    let window = open_it(&folder, cx);
    fs::write(folder.join("assets/herd.bsn"), "#Tree\n").unwrap();
    wait_words("Another program changed the file of herd.bsn", cx);
    manage::focus_the_list(window, cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    act(window, "scene::Delete", cx);
    wait_for_the_question("unsaved-question", window, cx);
    wait_words("“Save and delete” puts the scene into", cx);
    assert!(is_above("save-and-close", "trash", window, cx));
    press(window, "enter", cx);
    wait_id("save-copy", cx);
    for _ in 0..4 {
        if look(window, cx, |it| it.find("save-copy").focused()) == Some(Some(true)) {
            break;
        }
        press(window, "tab", cx);
    }
    press(window, "enter", cx);
    wait_so("the window of the system", cx, |cx| {
        cx.did_prompt_for_new_path()
    });
    let copy = desk.path("copy.bsn");
    let to = copy.clone();
    cx.simulate_new_path_selection(|_| Some(to));
    wait_words("Your work is in the copy.", cx);
    wait_without("“Save and delete” puts the scene into", cx);
    wait_so("what goes", cx, |cx| is_above("go-on", "trash", window, cx));
    press(window, "enter", cx);
    wait_so("the file in the trash", cx, |_| {
        desk.path("trash/herd.bsn").exists()
    });
    let text = fs::read_to_string(desk.path("trash/herd.bsn")).unwrap();
    assert_eq!(text, "#Tree\n");
    assert_eq!(copies(&copy), 2);
}

/// Another game with one scene.
fn farm(desk: &Desk, scene: &str) -> PathBuf {
    let folder = desk.game("farm", MAIN).unwrap();
    write(&folder.join("assets").join(scene), HUT).unwrap();
    folder
}

/// Opens a second project in a window of its own, and waits for its list of scenes.
fn open_beside(
    folder: &Path,
    window: AnyWindowHandle,
    scene: &str,
    cx: &mut TestAppContext,
) -> AnyWindowHandle {
    act(window, "wrensmith::OpenProject", cx);
    choose_in_the_dialog(folder, cx);
    click("trust", cx);
    let second = wait_for("the second project", cx, |it| {
        it.try_find("project").is_some() && it.window_handle() != window
    });
    wait_so("its scenes", cx, |cx| {
        words(second, cx).iter().any(|one| one.starts_with(scene))
    });
    second
}

fn copies(text: &Path) -> usize {
    fs::read_to_string(text).unwrap().matches("#Hut").count()
}

/// Two scenes with one name come to one file, also through another path. Only the first one is in there.
#[gpui_kit::test]
fn a_copy_never_takes_the_place_of_the_copy_of_another_scene(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["herd.bsn"]);
    let other = farm(&desk, "herd.bsn");
    for folder in [&folder, &other] {
        let game = ProjectRoot::open(folder).unwrap();
        keep_work(&desk, folder, "herd.bsn", identity(&game));
    }
    start(&desk, cx);
    let window = open_it(&folder, cx);
    let second = open_beside(&other, window, "herd.bsn", cx);
    // The list has the file before the app read what it kept of it.
    wait_so("the kept work", cx, |cx| {
        words(second, cx).iter().any(|one| one == NOT_SAVED)
    });
    choose(NOT_SAVED, second, cx);
    wait_so("the work of both", cx, |cx| {
        [window, second].map(|it| words(it, cx).iter().any(|one| one == "● herd.bsn")) == [true; 2]
    });
    for (folder, window) in [(&folder, window), (&other, second)] {
        fs::write(folder.join("assets/herd.bsn"), "#Tree\n").unwrap();
        wait_so("the change", cx, |cx| {
            let says = words(window, cx).join(" ");
            says.contains("Another program changed the file of")
        });
    }
    act(window, "wrensmith::Quit", cx);
    wait_id(("unsaved", 1_usize), cx);
    click("save-and-close", cx);
    wait_words("Not everything was saved, so nothing closed.", cx);
    let places = desk.path("places");
    fs::create_dir_all(&places).unwrap();
    let first = places.join("herd.bsn");
    let again = same_place(&desk, &places).join("herd.bsn");
    let second = places.join("herd-2.bsn");
    for (file, says) in [
        (&first, "Your work is in"),
        (&again, "This file has the copy of another scene already."),
        (&second, "Everything is safe now."),
    ] {
        click("save-copy", cx);
        wait_so("the window of the system", cx, |cx| {
            cx.did_prompt_for_new_path()
        });
        let file = file.clone();
        cx.simulate_new_path_selection(|_| Some(file));
        wait_words(says, cx);
    }
    assert_eq!((copies(&first), copies(&second)), (2, 2));
}

/// Another path to a folder: a link, or other letters where a link needs a right.
fn same_place(desk: &Desk, folder: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        let link = desk.path("link");
        std::os::unix::fs::symlink(folder, &link).unwrap();
        link
    }
    #[cfg(windows)]
    {
        drop(desk.path("link"));
        folder.to_str().unwrap().to_uppercase().into()
    }
}

/// The person can choose the file of the scene itself, and then it is not as it was. Meanwhile nothing else works, because
/// the window of the system stays open.
#[gpui_kit::test]
fn a_copy_in_the_own_file_says_so(cx: &mut TestAppContext) {
    let (desk, folder) = with_work();
    start(&desk, cx);
    let window = open_it(&folder, cx);
    fs::write(folder.join("assets/herd.bsn"), "#Tree\n").unwrap();
    wait_words("Another program changed the file of", cx);
    act(window, "panel::CloseTab", cx);
    click("save-and-close", cx);
    click("save-copy", cx);
    wait_so("the window of the system", cx, |cx| {
        cx.did_prompt_for_new_path()
    });
    press(window, "escape", cx);
    click("stay", cx);
    assert!(is_asked(cx), "the window of the system is still open");
    // It can be behind this window, and the same button brings it back. There is no second one.
    let mut person = VisualTestContext::from_window(window, cx);
    person.deactivate_window();
    click("save-copy", cx);
    assert_eq!(cx.update(|cx| cx.active_window()), Some(window));
    let own = same_place(&desk, &folder.join("assets")).join("herd.bsn");
    cx.simulate_new_path_selection(|_| Some(own));
    assert!(!cx.did_prompt_for_new_path(), "there is a second window");
    wait_words("Everything is safe now.", cx);
    let says = words(window, cx).join(" ");
    assert!(!says.contains("is as it was"), "{says}");
    assert_eq!(huts(&folder), 2);
    click("go-on", cx);
    wait_without("3D view of herd.bsn", cx);
}

/// Without a file in the project there is none that is as it was.
#[gpui_kit::test]
fn a_copy_of_a_gone_scene_names_no_file_in_the_project(cx: &mut TestAppContext) {
    let (desk, folder) = ask_about_a_gone_scene(cx);
    // A folder in the place of the file, so that it cannot be saved there.
    fs::create_dir_all(folder.join("assets/island.bsn")).unwrap();
    click("save-and-close", cx);
    click("save-copy", cx);
    fs::remove_dir(folder.join("assets/island.bsn")).unwrap();
    let copy = desk.path("island.bsn");
    cx.simulate_new_path_selection(|_| Some(copy.clone()));
    wait_words("Everything is safe now.", cx);
    wait_without("is as it was", cx);
    wait_without("the whole scene is lost", cx);
}

/// While the question stands in one window, the person opens a scene in another one and works there.
#[gpui_kit::test]
fn the_end_asks_about_a_project_that_came_meanwhile(cx: &mut TestAppContext) {
    let (desk, folder) = with_work();
    let other = farm(&desk, "barn.bsn");
    let game = ProjectRoot::open(&other).unwrap();
    keep_work(&desk, &other, "barn.bsn", identity(&game));
    start(&desk, cx);
    let window = open_it(&folder, cx);
    let second = open_beside(&other, window, "barn.bsn", cx);
    act(window, "wrensmith::Quit", cx);
    wait_id("unsaved-question", cx);
    choose("barn.bsn, Not saved yet", second, cx);
    wait_words("● barn.bsn", cx);
    let asks_about = |name: &'static str, cx: &mut TestAppContext| {
        let windows = cx.windows();
        windows.into_iter().any(|window| {
            let is_asked = look(window, cx, |it| it.try_find("unsaved-question").is_some());
            is_asked == Some(true) && words(window, cx).iter().any(|one| one == name)
        })
    };
    click("close-without-saving", cx);
    wait_so("the question about both", cx, |cx| {
        asks_about("barn.bsn", cx) && asks_about("herd.bsn", cx)
    });
    click("stay", cx);
    wait_for_the_end_of_the_question(cx);
    // Nothing of the first project went before that.
    wait_so("the work", cx, |cx| {
        words(window, cx).iter().any(|one| one == "● herd.bsn")
    });
    act(window, "wrensmith::Quit", cx);
    click("save-and-close", cx);
    wait_so("both files", cx, |cx| {
        cx.run_until_parked();
        huts(&folder) == 2 && copies(&other.join("assets/barn.bsn")) == 2
    });
}

/// Nothing is unsaved, and the game would end with the app.
#[gpui_kit::test]
async fn a_restart_asks_when_only_a_game_runs(cx: &mut TestAppContext) {
    const PLAYS: &str = "fn main() { std::thread::sleep(std::time::Duration::from_secs(600)) }\n";
    let mut desk = new_desk();
    let folder = desk.game("herd", PLAYS).unwrap();
    let mut updater = StandIn::new(ready());
    updater.installed = Some("/there/Wrensmith".into());
    desk.updater = Some(Arc::new(updater).updater());
    start(&desk, cx);
    open_folder(&folder, cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    click("run-game", cx);
    wait_work("The game runs", cx);
    let restart = cx.expect_restart();
    click("update", cx);
    click("restart", cx);
    wait_words("Stop the game and restart?", cx);
    wait_words("It stops when Wrensmith restarts.", cx);
    click("stay", cx);
    wait_for_the_end_of_the_question(cx);
    wait_work("The game runs", cx);
    click("restart", cx);
    click("go-on", cx);
    assert!(restart.await.is_ok());
}

/// The work stays until the folder takes it again.
#[cfg(unix)]
#[gpui_kit::test]
fn a_save_that_the_folder_refuses_keeps_the_work(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let (desk, folder) = with_work();
    let assets = folder.join("assets");
    start(&desk, cx);
    let window = open_it(&folder, cx);
    let usual = fs::metadata(&assets).unwrap().permissions();
    fs::set_permissions(&assets, fs::Permissions::from_mode(0o500)).unwrap();
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_words(
        "herd.bsn could not be saved. You may not write in its folder",
        cx,
    );
    wait_words(NOT_SAVED, cx);
    act(window, "panel::CloseTab", cx);
    click("save-and-close", cx);
    wait_words("Not everything was saved, so nothing closed.", cx);
    fs::set_permissions(&assets, usual).unwrap();
    click("save-and-close", cx);
    wait_without("3D view of herd.bsn", cx);
    wait_without(NOT_SAVED, cx);
    assert_eq!(huts(&folder), 2);
}

/// Work that waits from an earlier time is no part of the question, and stays.
#[gpui_kit::test]
fn a_project_closes_without_its_work_and_keeps_that_of_others(cx: &mut TestAppContext) {
    let (desk, folder) = with_work();
    let game = ProjectRoot::open(&folder).unwrap();
    keep_work(&desk, &folder, "other.bsn", identity(&game));
    start(&desk, cx);
    let window = open_it(&folder, cx);
    act(window, "wrensmith::CloseWindow", cx);
    wait_id("unsaved-question", cx);
    let rows = look(window, cx, |window| {
        window.find_all(("unsaved", 1_usize)).len()
    });
    assert_eq!(rows, Some(0), "only the open scene is in the question");
    click("close-without-saving", cx);
    wait_id("projects", cx);
    assert_eq!(huts(&folder), 1);
    open_folder(&folder, cx);
    wait_words("other.bsn, Not saved yet", cx);
    wait_without(NOT_SAVED, cx);
}

#[gpui_kit::test]
async fn a_restart_waits_for_the_answer(cx: &mut TestAppContext) {
    let (mut desk, folder) = with_work();
    let mut updater = StandIn::new(ready());
    updater.installed = Some("/there/Wrensmith".into());
    let updater = Arc::new(updater);
    desk.updater = Some(updater.updater());
    start(&desk, cx);
    open_it(&folder, cx);
    let restart = cx.expect_restart();
    let ask = |cx: &mut TestAppContext| {
        click("restart", cx);
        wait_words("Save before Wrensmith restarts?", cx);
        // The name with its folder stands only in the question, and not on the tab or in the list behind it.
        wait_so("the name of the scene", cx, |cx| {
            let words = all_words(cx);
            words.windows(2).any(|it| it == ["herd.bsn", "assets"])
        });
    };
    click("update", cx);
    ask(cx);
    click("stay", cx);
    wait_for_the_end_of_the_question(cx);
    assert_eq!(updater.wanted().len(), 0, "nothing was put in place");
    wait_words(NOT_SAVED, cx);
    // The window about the new version is still there.
    ask(cx);
    click("save-and-close", cx);
    wait_for_the_end_of_the_question(cx);
    assert!(restart.await.is_ok());
    assert_eq!(huts(&folder), 2);
}

/// The new version opens the scene as the answer left it.
#[gpui_kit::test]
fn a_restart_opens_the_scene_with_what_the_person_kept(cx: &mut TestAppContext) {
    for (answer, left) in [("save-and-close", 2), ("close-without-saving", 1)] {
        let cx = &mut cx.new_app();
        let (mut desk, folder) = with_work();
        begin(&mut desk, cx);
        open_it(&folder, cx);
        click("update", cx);
        click("restart", cx);
        wait_words("Save before Wrensmith restarts?", cx);
        click(answer, cx);
        wait_so("the list of the app that ends", cx, |_| {
            list(&desk).exists()
        });
        let mut next = cx.new_app();
        cx.quit();
        let cx = &mut next;
        begin(&mut desk, cx);
        wait_for("the picture", cx, draws("herd.bsn"));
        wait_without("● herd.bsn", cx);
        wait_without(NOT_SAVED, cx);
        assert_eq!(huts(&folder), left, "{answer}");
        cx.quit();
    }
}

/// The app asks about every scene, and "Save all" leaves nothing to ask.
#[gpui_kit::test]
fn save_all_writes_every_scene_with_work(cx: &mut TestAppContext) {
    let (desk, folder) = with_work();
    let game = ProjectRoot::open(&folder).unwrap();
    keep_work(&desk, &folder, "other.bsn", identity(&game));
    start(&desk, cx);
    let window = open_it(&folder, cx);
    choose("other.bsn, Not saved yet", window, cx);
    wait_words("● other.bsn", cx);
    act(window, "wrensmith::Quit", cx);
    wait_words("Save before you quit?", cx);
    wait_id(("unsaved", 1_usize), cx);
    click("stay", cx);
    wait_for_the_end_of_the_question(cx);
    act(window, "scene::SaveAll", cx);
    wait_without("Not saved yet", cx);
    assert_eq!(huts(&folder), 2);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
}

/// A game with an open scene that stands only in the app, and the question about its tab.
fn ask_about_a_gone_scene(cx: &mut TestAppContext) -> (Desk, PathBuf) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(folder.join("assets/island.bsn")).unwrap();
    wait_words("island.bsn, Not on the disk", cx);
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
    (desk, folder)
}

/// Nobody else has this scene, so it is more than a small edit.
#[gpui_kit::test]
fn the_question_says_that_a_whole_scene_would_be_lost(cx: &mut TestAppContext) {
    let (_desk, folder) = ask_about_a_gone_scene(cx);
    wait_words("Without saving, the whole scene is lost.", cx);
    click("save-and-close", cx);
    wait_without("3D view of island.bsn", cx);
    assert!(folder.join("assets/island.bsn").is_file());
}

/// The file comes back while the person reads, such as with Git, so nothing is left to throw away.
#[gpui_kit::test]
fn a_question_with_nothing_left_in_it_closes(cx: &mut TestAppContext) {
    let (_desk, folder) = ask_about_a_gone_scene(cx);
    fs::write(folder.join("assets/island.bsn"), HUT).unwrap();
    wait_without("ot on the disk", cx);
    click("close-without-saving", cx);
    wait_for_the_end_of_the_question(cx);
    wait_without("3D view of island.bsn", cx);
    assert!(folder.join("assets/island.bsn").is_file());
}

/// The bar counts a scene that nobody opened yet too, as the list of the scenes does.
#[gpui_kit::test]
fn the_place_says_when_a_scene_is_not_saved(cx: &mut TestAppContext) {
    const DOT: &str = "Scene, not saved yet";
    let (desk, folder) = with_work();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words(DOT, cx);
    choose(NOT_SAVED, window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    wait_words(DOT, cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    wait_without(DOT, cx);
    press(window, keys("cmd-z", "ctrl-z"), cx);
    wait_words(DOT, cx);
    // The button that stands in for the bar says it too.
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    wait_id("place", cx);
    let label = look(window, cx, |window| {
        window.find("place").label().map(str::to_owned)
    });
    assert_eq!(label.unwrap().as_deref(), Some(DOT));
}

fn is_whole(id: impl Into<ElementId>, window: AnyWindowHandle, cx: &mut TestAppContext) -> bool {
    is_above("save-and-close", id, window, cx)
}

/// Says whether a person sees all of this, between the top of the window and this button of the question.
pub(super) fn is_above(
    button: &'static str,
    id: impl Into<ElementId>,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> bool {
    let id = id.into();
    let seen = look(window, cx, |window| {
        let buttons = window.find(button).bounds();
        let part = window.find_all(id.clone());
        part.first().is_some_and(|part| {
            let part = part.bounds();
            part.top() >= px(0.) && part.bottom() <= buttons.top()
        })
    });
    seen == Some(true)
}

/// With the largest text, the smallest window and a strong contrast. Nobody touches a mouse in the question.
#[gpui_kit::test]
fn the_keyboard_reaches_everything_in_the_smallest_window(cx: &mut TestAppContext) {
    let names = ["a.bsn", "b.bsn", "c.bsn", "d.bsn", "e.bsn"];
    let (desk, folder) = prepare(&names);
    let game = ProjectRoot::open(&folder).unwrap();
    for name in names {
        keep_work(&desk, &folder, name, identity(&game));
    }
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    for name in names {
        choose(&format!("{name}, Not saved yet"), window, cx);
        wait_words(&format!("● {name}"), cx);
    }
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    let settings = desk.folders().unwrap().settings().join("settings.toml");
    for theme in ["light", "dark"] {
        size_text(200, &desk, window, cx);
        let look = format!(
            "interface.text_size = 200\ninterface.theme = \"{theme}\"\ninterface.contrast = \"strong\"\n"
        );
        write(&settings, &look).unwrap();
        wait_so("the look", cx, |cx| {
            let look = cx.update(|cx| look_of(cx));
            let is_dark = look.brightness == Brightness::Dark;
            look.contrast == Contrast::Strong && is_dark == (theme == "dark")
        });
        act(window, "wrensmith::CloseProject", cx);
        wait_id("unsaved-question", cx);
        for id in ["close-without-saving", "stay", "save-and-close"] {
            let button = look_at(id, window, cx);
            assert!(
                button.left() >= px(0.)
                    && button.right() <= px(800.)
                    && button.bottom() <= px(500.),
                "{id} is at {button:?}"
            );
        }
        assert!(!is_whole(("unsaved", 4_usize), window, cx));
        wait_so("the last scene", cx, |cx| {
            press(window, "pagedown", cx);
            is_whole(("unsaved", 4_usize), window, cx)
        });
        press(window, "escape", cx);
        wait_for_the_end_of_the_question(cx);
    }
    // The button in the row of a scene that fails comes into view with the focus.
    fs::write(folder.join("assets/e.bsn"), "#Tree\n").unwrap();
    wait_words("Another program changed the file of e.bsn", cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("unsaved-question", cx);
    press(window, "enter", cx);
    wait_words("Not everything was saved, so nothing closed.", cx);
    let has_focus = |cx: &mut TestAppContext| {
        look(window, cx, |it| it.find("save-copy").focused()) == Some(Some(true))
    };
    for _ in 0..8 {
        if has_focus(cx) {
            break;
        }
        press(window, "tab", cx);
    }
    assert!(has_focus(cx));
    wait_so("the button for a copy", cx, |cx| {
        is_whole("save-copy", window, cx)
    });
    press(window, "enter", cx);
    wait_so("the window of the system", cx, |cx| {
        cx.did_prompt_for_new_path()
    });
    cx.simulate_new_path_selection(|_| None);
    wait_so("the buttons", cx, |cx| {
        look(window, cx, |it| it.find("save-and-close").disabled()) != Some(Some(true))
    });
    press(window, "escape", cx);
    wait_for_the_end_of_the_question(cx);
    wait_words("3D view of e.bsn", cx);
}

fn look_at(id: &'static str, window: AnyWindowHandle, cx: &mut TestAppContext) -> Bounds<Pixels> {
    look(window, cx, |window| window.find(id).bounds()).unwrap()
}
