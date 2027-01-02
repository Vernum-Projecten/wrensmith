// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! "Restart now" ends one app, and the next one opens the same projects.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{AnyWindowHandle, TestAppContext};

use crate::another_folder::has;
use crate::desk::{Desk, write};
use crate::person::*;
use crate::scenes::{act_with, activate, choose, draws, open_and_trust, prepare, starts};
use crate::stand_in::{StandIn, ready};

/// Stands in the tab of a scene.
const NOT_TRUSTED: &str = "Wrensmith draws its scenes when you trust it";

/// Where the list stands. Only the test of a broken one writes there.
pub(crate) fn list(desk: &Desk) -> PathBuf {
    desk.folders().unwrap().data().join("open-again.json")
}

pub(crate) fn begin(desk: &mut Desk, cx: &mut TestAppContext) {
    desk.updater = Some(Arc::new(StandIn::new(ready())).updater());
    start(desk, cx);
}

/// Restarts the app with the button of the update window, and returns the next one.
fn restart(desk: &Desk, cx: &mut TestAppContext) -> TestAppContext {
    click("update", cx);
    restart_now(desk, cx)
}

fn restart_now(desk: &Desk, cx: &mut TestAppContext) -> TestAppContext {
    click("restart", cx);
    // The desks say first that no work is on its way.
    wait_so("the list of the app that ends", cx, |_| list(desk).exists());
    let next = cx.new_app();
    cx.quit();
    next
}

/// Returns what each window shows: the folder of its project, or nothing for the start screen.
fn open_projects(desk: &Desk, cx: &mut TestAppContext) -> Vec<Option<String>> {
    let mut all = Vec::new();
    for window in cx.windows() {
        let words = words(window, cx);
        let games = ["herd", "stranger"].map(|name| shown(desk, &desk.games().join(name)));
        let is_home = has("home", window, cx);
        let shows = games.into_iter().find(|game| words.contains(game));
        all.push(shows.filter(|_| !is_home));
    }
    all.sort();
    all
}

/// Opens a project without trust, from any window.
fn open_only(folder: &Path, window: AnyWindowHandle, cx: &mut TestAppContext) -> AnyWindowHandle {
    act(window, "wrensmith::OpenProject", cx);
    choose_in_the_dialog(folder, cx);
    click("open-without-trust", cx);
    wait_id("ask-about-trust", cx)
}

/// Lets everything happen that would come by itself.
fn let_it_go_on(cx: &TestAppContext) {
    for _ in 0..20 {
        step(cx);
    }
}

#[gpui_kit::test]
fn a_restart_opens_the_projects_and_scenes_of_before(cx: &mut TestAppContext) {
    let (mut desk, trusted) = prepare(&["island.bsn", "second.bsn"]);
    let other = desk.game("stranger", MAIN).unwrap();
    write(&other.join("assets/beach.bsn"), "").unwrap();
    begin(&mut desk, cx);
    let window = open_and_trust(&trusted, cx);
    wait_work("The game is built", cx);
    for scene in ["island.bsn", "second.bsn"] {
        choose(scene, window, cx);
        wait_for("the picture", cx, draws(scene));
    }
    let without = open_only(&other, window, cx);
    assert_eq!(cx.windows().len(), 2);
    // With the keys alone: the first time hides the panel, and the second one shows it with the focus. Tab goes
    // into its list.
    wait_words("beach.bsn", cx);
    activate(without, cx);
    let scenes = serde_json::json!({ "panel": "scenes" });
    act_with(without, "panel::Toggle", scenes.clone(), cx);
    wait_so("no list", cx, |cx| !has("scenes", without, cx));
    act_with(without, "panel::Toggle", scenes, cx);
    wait_so("the list", cx, |cx| has("scenes", without, cx));
    press(without, "tab", cx);
    press(without, "down", cx);
    press(without, "enter", cx);
    wait_words(NOT_TRUSTED, cx);
    // The button stands in both windows, and the person uses the one of the first project.
    activate(window, cx);
    let button = center("update", window, cx);
    click_at(window, button, cx);

    let mut next = restart_now(&desk, cx);
    // The one that was used last opens last, so it is in front again.
    let text = fs::read_to_string(list(&desk)).unwrap();
    assert!(text.find("stranger") < text.find("herd"), "{text}");
    let cx = &mut next;
    begin(&mut desk, cx);
    wait_for("the scene that was in front", cx, draws("second.bsn"));
    // Nobody asks about the one without trust, and nothing of it runs.
    let without = wait_words(NOT_TRUSTED, cx);
    assert!(words(without, cx).contains(&"beach.bsn".to_owned()));
    wait_so("the end of the start screen", cx, |cx| {
        cx.windows().len() == 2
    });
    assert!(!list(&desk).exists(), "it holds for one start");
    assert_eq!(starts(&desk).len(), 2, "one engine in each app");
    cx.quit();
}

/// The scripts `packaging/*/update.*` press the same keys in the installed app, where nobody reads the words.
#[gpui_kit::test]
fn the_keys_of_the_trial_open_a_scene_and_find_it_again(cx: &mut TestAppContext) {
    let (mut desk, _) = prepare(&[]);
    let game = desk.game("stranger", MAIN).unwrap();
    write(&game.join("assets/scenes/first.bsn"), "").unwrap();
    begin(&mut desk, cx);
    let home = wait_id("home", cx);
    let window = open_only(&game, home, cx);
    wait_words("first.bsn", cx);
    for key in ["f6", "f6", "tab", "down", "enter"] {
        press(window, key, cx);
    }
    wait_words(NOT_TRUSTED, cx);
    let mut next = restart(&desk, cx);
    let cx = &mut next;
    begin(&mut desk, cx);
    let window = wait_words(NOT_TRUSTED, cx);
    wait_so("one window", cx, |cx| cx.windows().len() == 1);
    for key in ["f6", "f6", "f6", keys("cmd-w", "ctrl-w")] {
        press(window, key, cx);
    }
    let_it_go_on(cx);
    let only = [Some(shown(&desk, &game))];
    assert_eq!(open_projects(&desk, cx), only, "only the scene closed");
    assert!(!all_words(cx).iter().any(|it| it.contains(NOT_TRUSTED)));
    press(window, keys("cmd-w", "ctrl-w"), cx);
    wait_so("the end of the project", cx, |cx| {
        open_projects(&desk, cx) == [None]
    });
    cx.quit();
}

/// The trust in the old folder says nothing about the new one.
#[gpui_kit::test]
fn another_folder_in_the_place_asks_and_one_that_is_gone_says_so(cx: &mut TestAppContext) {
    let (mut desk, folder) = prepare(&[]);
    begin(&mut desk, cx);
    open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    let mut next = restart(&desk, cx);
    let cx = &mut next;
    fs::rename(&folder, folder.with_file_name("moved")).unwrap();
    desk.game("herd", MAIN).unwrap();
    begin(&mut desk, cx);
    wait_words("Another project is in this folder now", cx);
    click("trust", cx);
    wait_work("The game is built", cx);
    let mut next = restart(&desk, cx);
    let cx = &mut next;
    fs::rename(&folder, folder.with_file_name("moved-too")).unwrap();
    begin(&mut desk, cx);
    wait_words("The folder is gone", cx);
    cx.quit();
}

/// The project of before had no trust, and the new one in its place gets none either.
#[gpui_kit::test]
fn another_folder_in_the_place_of_one_without_trust_has_none(cx: &mut TestAppContext) {
    let (mut desk, folder) = prepare(&[]);
    begin(&mut desk, cx);
    let home = wait_id("home", cx);
    open_only(&folder, home, cx);
    let mut next = restart(&desk, cx);
    let cx = &mut next;
    fs::rename(&folder, folder.with_file_name("moved")).unwrap();
    let other = desk.game("herd", MAIN).unwrap();
    write(&other.join("build.rs"), TRAP).unwrap();
    begin(&mut desk, cx);
    wait_id("ask-about-trust", cx);
    let_it_go_on(cx);
    assert_eq!(open_projects(&desk, cx), [Some(shown(&desk, &other))]);
    assert!(!other.join("ran").exists() && !other.join("target").exists());
    cx.quit();
}

/// The one that is gone comes first here, and the other one opens all the same.
#[gpui_kit::test]
fn a_project_that_is_gone_keeps_no_other_one_closed(cx: &mut TestAppContext) {
    let (mut desk, folder) = prepare(&[]);
    let other = desk.game("stranger", MAIN).unwrap();
    begin(&mut desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    let last = open_only(&other, window, cx);
    activate(last, cx);
    let button = center("update", last, cx);
    click_at(last, button, cx);
    let mut next = restart_now(&desk, cx);
    let text = fs::read_to_string(list(&desk)).unwrap();
    assert!(text.find("herd") < text.find("stranger"), "{text}");
    let cx = &mut next;
    fs::rename(&folder, folder.with_file_name("moved")).unwrap();
    begin(&mut desk, cx);
    wait_words("The folder is gone", cx);
    click("cancel", cx);
    wait_id("ask-about-trust", cx);
    assert!(open_projects(&desk, cx).contains(&Some(shown(&desk, &other))));
    cx.quit();
}

/// The person trusted one branch and opened another one without trust. By the time of the restart the first one
/// is there again, and its answer is still on the disk.
#[gpui_kit::test]
fn an_old_answer_gives_no_trust_after_a_restart(cx: &mut TestAppContext) {
    let (mut desk, folder) = prepare(&[]);
    begin(&mut desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    act(window, "wrensmith::CloseProject", cx);
    let home = wait_id("home", cx);
    let script = folder.join(".cargo/config.toml");
    write(&script, "[build]\nrustc-wrapper = \"./tools/wrapper\"\n").unwrap();
    open_only(&folder, home, cx);
    fs::remove_file(&script).unwrap();
    let mut next = restart(&desk, cx);
    let cx = &mut next;
    begin(&mut desk, cx);
    wait_id("ask-about-trust", cx);
    let_it_go_on(cx);
    wait_id("ask-about-trust", cx);
    assert!(!all_words(cx).iter().any(|it| it == "The game is built"));
    cx.quit();
}

#[gpui_kit::test]
fn an_ordinary_end_opens_nothing_the_next_time(cx: &mut TestAppContext) {
    let (mut desk, folder) = prepare(&[]);
    begin(&mut desk, cx);
    let home = wait_id("home", cx);
    open_only(&folder, home, cx);
    let mut next = cx.new_app();
    cx.quit();
    assert!(!list(&desk).exists());
    let cx = &mut next;
    begin(&mut desk, cx);
    wait_id("home", cx);
    let_it_go_on(cx);
    assert_eq!(open_projects(&desk, cx), [None]);
    cx.quit();
}

/// An older version can come back after the newer one wrote it in another way.
#[gpui_kit::test]
fn a_list_that_the_app_cannot_read_opens_nothing_and_goes(cx: &mut TestAppContext) {
    for text in ["", "{", r#"{"projects":[{"folder":"/a"}]}"#] {
        let cx = &mut cx.new_app();
        let (mut desk, _) = prepare(&[]);
        write(&list(&desk), text).unwrap();
        begin(&mut desk, cx);
        wait_id("home", cx);
        wait_so("the end of the list", cx, |_| !list(&desk).exists());
        assert_eq!(open_projects(&desk, cx), [None], "{text}");
        cx.quit();
    }
}
