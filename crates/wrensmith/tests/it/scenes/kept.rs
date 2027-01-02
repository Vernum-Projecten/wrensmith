// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app holds the scenes, whatever the engine and the disk do (ADR 0048).

use wrensmith::theme::{InterfaceSize, Look, set_look};
use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;
use wrensmith_scene::file::{InProject, Recovery, SceneName};
use wrensmith_scene::{Author, Command, Edit, OpenScene};

use gpui_kit::OperatingSystem;
use wrensmith::menus::Menus;

use super::*;
use crate::desk::{LONG, wait_until};

/// The file is gone, so the next picture can only come from what the app has.
#[gpui_kit::test]
fn a_scene_outlives_its_engine_and_is_not_read_again(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(folder.join("assets/island.bsn")).unwrap();
    starts(&desk).remove(0).end();
    wait_so("the next engine", cx, |_| starts(&desk).len() == 2);
    wait_for("the picture", cx, draws("island.bsn"));
}

/// The engine starts for ever. What is wrong with a file is known long before that.
#[gpui_kit::test]
fn a_scene_that_cannot_be_read_says_so_while_the_engine_starts(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["mistake.bsn", "gone.bsn"]);
    write(&desk.path("programs/mute"), "").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("gone.bsn", cx);
    choose("mistake.bsn", window, cx);
    wait_words("in line 3 of its file: The file ends too early", cx);
    let waits = |cx: &mut TestAppContext| {
        act_with(
            window,
            "panel::Open",
            serde_json::json!({ "tab": "scene" }),
            cx,
        );
        wait_so("the words of the tree and the inspector", cx, |cx| {
            let words = words(window, cx);
            let says = |it: &&String| it.contains("when its file can be read again");
            words.iter().filter(says).count() == 2
        });
    };
    waits(cx);
    act_with(
        window,
        "panel::Open",
        serde_json::json!({ "tab": "scenes" }),
        cx,
    );
    fs::remove_file(folder.join("assets/gone.bsn")).unwrap();
    go_to("gone.bsn", window, cx);
    wait_words("Its file is gone", cx);
    waits(cx);
    assert!(starts(&desk).len() <= 1, "no engine had to end for this");
}

#[gpui_kit::test]
fn the_window_goes_on_while_the_disk_of_a_scene_says_nothing(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "other.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("other.bsn", cx);
    wait_work("The game is built", cx);
    write(&desk.path("silent"), "").unwrap();
    choose("island.bsn", window, cx);
    wait_so("the look", cx, |_| desk.path("held").exists());
    go_to("other.bsn", window, cx);
    wait_words("3D view of other.bsn", cx);
    act(window, "panel::CloseTab", cx);
    wait_words("3D view of island.bsn", cx);
    assert!(starts(&desk).is_empty());
    fs::remove_file(desk.path("silent")).unwrap();
    wait_for("the picture", cx, draws("island.bsn"));
}

/// Waits until no window says this any more.
pub(super) fn wait_without(words: &str, cx: &mut TestAppContext) {
    wait_so(&format!("the end of {words}"), cx, |cx| {
        !all_words(cx).iter().any(|it| it.contains(words))
    });
}

/// The app has the last copy then, so nothing may look as if it were lost (ADR 0048).
#[gpui_kit::test]
fn a_scene_whose_file_is_gone_says_so_and_can_be_saved_again(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "other.bsn"]);
    let file = folder.join("assets/island.bsn");
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(&file).unwrap();
    wait_words(
        "island.bsn is not on the disk any more. Wrensmith still has it.",
        cx,
    );
    wait_words("Not on the disk", cx);
    wait_for("the picture beside it", cx, draws("island.bsn"));

    // Closing asks first, because nobody else has the scene.
    act(window, "panel::CloseTab", cx);
    click("stay", cx);
    wait_words("island.bsn is not on the disk any more", cx);

    click("save-again", cx);
    wait_without("ot on the disk", cx);
    wait_words("island.bsn is saved.", cx);
    assert_eq!(fs::read_to_string(&file).unwrap(), HUT);
}

fn bounds(
    id: &'static str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    look(window, cx, |window| window.find(id).bounds()).unwrap()
}

/// The smallest window with the largest text has no room for the card and the line at once.
#[gpui_kit::test]
fn the_line_about_a_file_covers_no_button_of_the_card(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["crash-a.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("crash-a.bsn", window, cx);
    wait_words("This scene stays closed", cx);
    let card = |cx: &mut TestAppContext| bounds("scene-card", window, cx);
    let before = card(cx);
    fs::remove_file(folder.join("assets/crash-a.bsn")).unwrap();
    wait_words("crash-a.bsn is not on the disk any more", cx);
    assert_eq!(card(cx), before, "the line moves nothing");

    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    let largest = Look {
        size: InterfaceSize::LARGEST,
        ..Look::default()
    };
    cx.update(|cx| set_look(largest, cx));
    cx.run_until_parked();
    for _ in 0..60 {
        let has_focus = look(window, cx, |window| window.find("open-again").focused());
        if has_focus == Some(Some(true)) {
            break;
        }
        press(window, "tab", cx);
    }
    let button = bounds("open-again", window, cx);
    let line = bounds("file-gone", window, cx);
    assert!(button.bottom() <= line.top(), "{button:?} {line:?}");
}

/// Somebody who needs large text reads all of it, and the name of the button too.
#[gpui_kit::test]
fn a_line_is_whole_in_the_smallest_window_with_large_text(cx: &mut TestAppContext) {
    see_the_whole_line(cx);
}

/// Windows and Linux have their menus in the window, which takes a row from the view.
#[gpui_kit::test]
fn a_line_is_whole_below_a_row_of_menus_too(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Menus::new(OperatingSystem::Linux)));
    see_the_whole_line(cx);
}

fn see_the_whole_line(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(folder.join("assets/island.bsn")).unwrap();
    wait_id("file-gone", cx);
    size_text(200, &desk, window, cx);
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    read(cx);
    let view = bounds("view", window, cx);
    let line = bounds("file-gone", window, cx);
    let button = bounds("save-again", window, cx);
    let shown = bounds("line-words", window, cx);
    let words = bounds("line-text", window, cx);
    assert!(line.top() >= view.top(), "{line:?} {view:?}");
    assert!(button.bottom() <= view.bottom(), "{button:?} {view:?}");
    assert!(button.top() >= shown.bottom(), "{button:?} {shown:?}");
    assert!(
        button.size.width > button.size.height * 2.,
        "it has its name"
    );
    let end = shown.bottom() + px(0.5);
    let is_whole = words.top() >= shown.top() && words.bottom() <= end;
    assert!(is_whole, "{words:?} {shown:?} {line:?} {view:?}");
}

/// The view is narrow between its panels, so a button of the line goes below its words.
#[gpui_kit::test]
fn a_line_with_two_buttons_covers_no_button_of_the_card(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_with_the_tree(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    click("view", cx);
    press(window, "delete", cx);
    wait_id("add-first", cx);
    act_with(
        window,
        "panel::Open",
        serde_json::json!({ "tab": "inspector" }),
        cx,
    );
    cx.simulate_window_resize(window, size(px(800.), px(500.)));
    fs::write(folder.join("assets/island.bsn"), "#Tower\n").unwrap();
    wait_id("file-changed", cx);
    let button = bounds("add-first", window, cx);
    let line = bounds("file-changed", window, cx);
    let save = bounds("save-again", window, cx);
    assert!(save.top() > line.center().y, "{save:?} {line:?}");
    assert!(button.bottom() <= line.top(), "{button:?} {line:?}");

    // With large text both scroll in a half of their own, and the keyboard brings each button into sight.
    size_text(200, &desk, window, cx);
    for (id, is_below) in [
        ("take-file", true),
        ("save-again", true),
        ("add-first", false),
    ] {
        focus_with_keys(id, "shift-tab", window, cx);
        let (view, button) = (bounds("view", window, cx), bounds(id, window, cx));
        let middle = view.center().y;
        let (top, bottom) = if is_below {
            (middle, view.bottom())
        } else {
            (view.top(), middle)
        };
        assert!(button.top() >= top - px(1.), "{id}: {button:?} {view:?}");
        assert!(
            button.bottom() <= bottom + px(1.),
            "{id}: {button:?} {view:?}"
        );
    }
}

/// Goes with this key until the button has the focus, and lets it come into sight.
pub(super) fn focus_with_keys(
    id: &'static str,
    key: &str,
    window: AnyWindowHandle,
    cx: &mut TestAppContext,
) {
    let has_focus = |window: &Window| window.find(id).focused() == Some(true);
    for _ in 0..80 {
        if look(window, cx, has_focus) == Some(true) {
            break;
        }
        press(window, key, cx);
    }
    assert_eq!(look(window, cx, has_focus), Some(true), "{id}");
    read(cx);
}

/// The file goes right before the person closes the tab. The desk can know that before the window does.
#[gpui_kit::test]
fn a_file_that_goes_right_before_its_tab_closes_is_in_the_question(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(folder.join("assets/island.bsn")).unwrap();
    let kept = Recovery::folder(&desk.folders().unwrap());
    let is_kept = || fs::read_dir(&kept).is_ok_and(|mut files| files.next().is_some());
    assert!(wait_until(LONG, || (), is_kept));
    act(window, "panel::CloseTab", cx);
    wait_id("unsaved-question", cx);
    wait_words("Its file is gone from the disk", cx);
}

/// The project asks for trust again in the same window, and the desk closes with every scene.
#[gpui_kit::test]
fn kept_work_stays_in_the_list_when_the_trust_ends(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(folder.join("assets/island.bsn")).unwrap();
    wait_words("island.bsn, Not on the disk", cx);
    write(&folder.join(".cargo/config.toml"), "[env]\nA = \"1\"\n").unwrap();
    activate(window, cx);
    wait_words("This project is not trusted", cx);
    wait_words("island.bsn, Not on the disk", cx);
}

/// It was gone, and another program brings back something that is no scene.
#[gpui_kit::test]
fn a_file_that_comes_back_broken_leaves_the_scene_as_it_was(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    let file = folder.join("assets/island.bsn");
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(&file).unwrap();
    wait_words("island.bsn is not on the disk any more", cx);
    fs::write(&file, MISTAKE).unwrap();
    wait_words(
        "it has a mistake in line 3 now. Wrensmith still has the scene",
        cx,
    );
    wait_for("the picture beside it", cx, draws("island.bsn"));
    fs::write(&file, HUT).unwrap();
    wait_without("it has a mistake in line 3 now", cx);
}

/// Leaves an edit of a scene that no file has, as a crash leaves it: a second hut.
pub(crate) fn keep_work(desk: &Desk, folder: &Path, scene: &str, project: Option<String>) {
    let mut open = OpenScene::from_file(HUT).unwrap();
    let things = open.document().all_things();
    let edit = Edit::Duplicate { things };
    open.run(&Command::new(Author::Person, vec![edit])).unwrap();
    let game = ProjectRoot::open(folder).unwrap();
    let file = game.resolve(format!("assets/{scene}")).unwrap();
    let own = project.map(|project| InProject {
        project,
        path: format!("assets/{scene}"),
    });
    let name = SceneName::new(file.absolute().display().to_string(), own);
    let recovery = Recovery::folder(&desk.folders().unwrap());
    Recovery::of(&open, &name).save(&recovery).unwrap();
}

/// After the next start nobody has the scene open, and only the kept edits know of it.
#[gpui_kit::test]
fn scenes_with_kept_work_stand_in_the_list_when_the_project_opens_again(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn", "herd.bsn", "old.bsn"]);
    let game = ProjectRoot::open(&folder).unwrap();
    keep_work(&desk, &folder, "herd.bsn", identity(&game));
    // A disk with FAT does not tell which project was there.
    keep_work(&desk, &folder, "old.bsn", None);

    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("herd.bsn, Not saved yet", cx);
    let old = "old.bsn, Not saved yet. Perhaps from another project";
    wait_words(old, cx);
    choose(old, window, cx);
    wait_words("so they may come from a project that was here before", cx);
    go_to("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(folder.join("assets/island.bsn")).unwrap();
    wait_words("island.bsn, Not on the disk", cx);
    // The work is kept when the trust ends, so then nothing is left to ask.
    act(window, "wrensmith::StopTrusting", cx);
    wait_words("This project is not trusted", cx);
    act(window, "wrensmith::CloseProject", cx);
    wait_id("projects", cx);
    open_folder(&folder, cx);
    click("trust", cx);
    let window = wait_words("island.bsn, Not on the disk", cx);
    wait_words("herd.bsn, Not saved yet", cx);
    choose("island.bsn, Not on the disk", window, cx);
    wait_words("island.bsn is not on the disk any more", cx);
    click("save-again", cx);
    wait_without("ot on the disk", cx);
    assert!(folder.join("assets/island.bsn").is_file());
}

/// Without rights the save fails, and the reason stands there with the button.
#[cfg(unix)]
#[gpui_kit::test]
fn a_save_that_fails_says_why_and_can_be_tried_again(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;
    let (desk, folder) = prepare(&["island.bsn"]);
    let assets = folder.join("assets");
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    fs::remove_file(assets.join("island.bsn")).unwrap();
    wait_words("island.bsn is not on the disk any more", cx);
    let usual = fs::metadata(&assets).unwrap().permissions();
    fs::set_permissions(&assets, fs::Permissions::from_mode(0o500)).unwrap();
    click("save-again", cx);
    wait_words(
        "island.bsn could not be saved. You may not write in its folder",
        cx,
    );
    fs::set_permissions(&assets, usual).unwrap();
    click("save-again", cx);
    wait_without("ot on the disk", cx);
    assert!(assets.join("island.bsn").is_file());
}
