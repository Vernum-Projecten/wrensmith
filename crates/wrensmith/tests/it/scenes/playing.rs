// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The game starts with what the person sees in the scenes.

use wrensmith_project::ProjectRoot;
use wrensmith_project::trust::identity;

use super::kept::{keep_work, wait_without};
use super::*;
use crate::desk::LONG;

const RUN: &str = "wrensmith::RunGame";
const DID_NOT_START: &str = "The game did not start";

/// A game that keeps what its scenes were at the start, and counts its starts.
const LOOKS: &str = "use std::io::Write as _;\nfn main() {\n    \
    for scene in [\"herd\", \"barn\"] {\n        \
        std::fs::copy(format!(\"assets/{scene}.bsn\"), format!(\"{scene}.seen\")).unwrap();\n    }\n    \
    let starts = std::fs::OpenOptions::new().create(true).append(true).open(\"starts\");\n    \
    starts.unwrap().write_all(b\"one \").unwrap();\n}\n";

fn huts(file: &Path) -> usize {
    fs::read_to_string(file).unwrap().matches("#Hut").count()
}

/// Opens two scenes with an edit in each that no file has. The barn is behind the herd.
fn with_work(cx: &mut TestAppContext) -> (Desk, PathBuf, AnyWindowHandle) {
    let (desk, folder) = prepare(&["herd.bsn", "barn.bsn"]);
    write(&folder.join("src/main.rs"), LOOKS).unwrap();
    let game = ProjectRoot::open(&folder).unwrap();
    for scene in ["herd.bsn", "barn.bsn"] {
        keep_work(&desk, &folder, scene, identity(&game));
    }
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    for scene in ["barn.bsn", "herd.bsn"] {
        let row = format!("{scene}, Not saved yet");
        wait_words(&row, cx);
        choose(&row, window, cx);
        wait_for("the picture", cx, draws(scene));
    }
    (desk, folder, window)
}

/// The button says it also while a scene is in front. Cargo takes its time.
pub(super) fn wait_until_it_can_run(cx: &mut TestAppContext) {
    let window = wait_id("bar-run", cx);
    let cx = std::cell::RefCell::new(cx);
    let can_run = wait_until(
        LONG,
        || step(&cx.borrow()),
        || {
            // While the game runs, the button for the stop is in its place.
            let is_on = |window: &Window| {
                let buttons = window.find_all("bar-run");
                buttons.iter().any(|it| it.disabled() != Some(true))
            };
            look(window, &mut cx.borrow_mut(), is_on) == Some(true)
        },
    );
    assert!(can_run, "the game never got ready");
}

fn starts(folder: &Path) -> usize {
    let starts = fs::read_to_string(folder.join("starts")).unwrap_or_default();
    starts.split_whitespace().count()
}

fn wait_starts(count: usize, folder: &Path, cx: &mut TestAppContext) {
    wait_until_it_can_run(cx);
    assert_eq!(starts(folder), count);
}

#[gpui_kit::test]
fn the_game_shows_every_scene_as_the_person_sees_it(cx: &mut TestAppContext) {
    let (_desk, folder, window) = with_work(cx);
    // Somebody who presses twice gets one game.
    act(window, RUN, cx);
    act(window, RUN, cx);
    wait_starts(1, &folder, cx);
    assert_eq!(huts(&folder.join("herd.seen")), 2);
    assert_eq!(huts(&folder.join("barn.seen")), 2, "the tab behind it");
    wait_without("Not saved yet", cx);

    // Undo goes on. The save before it can still be on its way, and is too early for it.
    click("bar-undo", cx);
    wait_words("herd.bsn, Not saved yet", cx);
    click("bar-redo", cx);
    press(window, keys("cmd-s", "ctrl-s"), cx);
    click("bar-undo", cx);
    act(window, RUN, cx);
    wait_starts(2, &folder, cx);
    assert_eq!(huts(&folder.join("herd.seen")), 1);
}

#[gpui_kit::test]
fn no_game_starts_while_another_program_changed_a_scene(cx: &mut TestAppContext) {
    let (_desk, folder, window) = with_work(cx);
    let barn = folder.join("assets/barn.bsn");
    fs::write(&barn, "#Tree\n").unwrap();
    act(window, RUN, cx);
    wait_words(DID_NOT_START, cx);
    wait_words(
        "barn.bsn is not saved, so the game would not show it as you see it.",
        cx,
    );
    assert_eq!(fs::read_to_string(&barn).unwrap(), "#Tree\n");
    assert_eq!(starts(&folder), 0);
    click("show-why", cx);
    wait_for("the picture", cx, draws("barn.bsn"));
    wait_words("Another program changed barn.bsn too", cx);
    wait_for("the look at the file", cx, |window| {
        let save = window.find_all("save-again");
        save.iter().any(|it| it.disabled() != Some(true))
    });
    click("save-again", cx);
    wait_without(DID_NOT_START, cx);
    act(window, RUN, cx);
    wait_starts(1, &folder, cx);
    assert_eq!(huts(&folder.join("barn.seen")), 2);
}

/// As with a full disk.
#[cfg(unix)]
#[gpui_kit::test]
fn no_game_starts_when_the_disk_takes_no_scene(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt as _;

    let (_desk, folder, window) = with_work(cx);
    let assets = folder.join("assets");
    let usual = fs::metadata(&assets).unwrap().permissions();
    fs::set_permissions(&assets, fs::Permissions::from_mode(0o500)).unwrap();
    act(window, RUN, cx);
    wait_words(DID_NOT_START, cx);
    wait_words(
        "barn.bsn and herd.bsn are not saved, so the game would not show them as you see them.",
        cx,
    );
    fs::set_permissions(&assets, usual).unwrap();
    assert_eq!(starts(&folder), 0);
    act(window, RUN, cx);
    wait_starts(1, &folder, cx);
    wait_without(DID_NOT_START, cx);
}

/// The person decides whether a file comes back that somebody took away.
#[gpui_kit::test]
fn no_game_starts_while_the_file_of_a_scene_is_gone(cx: &mut TestAppContext) {
    let (_desk, folder, window) = with_work(cx);
    let barn = folder.join("assets/barn.bsn");
    fs::remove_file(&barn).unwrap();
    wait_words("barn.bsn, Not on the disk", cx);
    act(window, RUN, cx);
    wait_words(DID_NOT_START, cx);
    wait_words("Its file is not on the disk any more", cx);
    assert!(!barn.exists());
    assert_eq!(huts(&folder.join("assets/herd.bsn")), 1, "nothing is saved");
    click("show-why", cx);
    wait_for("the picture", cx, draws("barn.bsn"));
    click("save-again", cx);
    wait_without(DID_NOT_START, cx);
    act(window, RUN, cx);
    wait_starts(1, &folder, cx);
    assert_eq!(huts(&folder.join("barn.seen")), 2);
}
