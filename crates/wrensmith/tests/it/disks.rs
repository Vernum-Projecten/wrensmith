// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A project on a disk that goes and comes back. Making one needs the rights of an administrator on Linux
//! and Windows, so only `cargo nextest run -p wrensmith --run-ignored only disks` runs this.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;
use wrensmith_test_disks::{Disk, Kind};

use crate::another_folder::copy;
#[cfg(unix)]
use crate::another_folder::rename;
#[cfg(unix)]
use crate::desk::write;
use crate::person::*;
#[cfg(unix)]
use crate::scenes::kept::keep_work;
use crate::scenes::{activate, choose, draws, open_and_trust, prepare, starts};

const AWAY: &str = "The folder of this project is not there now";

/// Shows a scene of a project on this disk, and pulls it out.
#[expect(clippy::unwrap_used, reason = "a helper of a test may fail the test")]
fn pull_out(kind: Kind, cx: &mut TestAppContext, came_back: impl FnOnce(&mut TestAppContext)) {
    let (desk, usual) = prepare(&["island.bsn"]);
    let stick = Disk::make(kind, 40, &desk.path("one.dmg"), &desk.path("disk")).unwrap();
    let folder = stick.at.join("herd");
    copy(&usual, &folder);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    choose("island.bsn", window, cx);
    wait_for("the picture", cx, draws("island.bsn"));
    stick.take_away().unwrap();
    activate(window, cx);
    wait_words(AWAY, cx);
    let asks = look(window, cx, |window| {
        window.try_find("look-at-folder").is_some()
    });
    assert_eq!(asks, Some(false));
    stick.connect().unwrap();
    came_back(cx);
    assert_eq!(starts(&desk).len(), 1);
}

#[gpui_kit::test]
#[ignore = "it makes a disk"]
fn the_scene_comes_back_with_a_disk_that_says_who_it_is(cx: &mut TestAppContext) {
    pull_out(Kind::Usual, cx, |cx| {
        wait_so("the end of the words", cx, |cx| {
            !all_words(cx).iter().any(|it| it.contains(AWAY))
        });
        wait_for("the picture", cx, draws("island.bsn"));
    });
}

/// On Windows every disk says enough.
#[cfg(unix)]
#[gpui_kit::test]
#[ignore = "it makes a disk"]
fn a_disk_that_says_little_brings_the_question_when_it_is_back(cx: &mut TestAppContext) {
    pull_out(Kind::ExFat, cx, |cx| {
        wait_words(
            "its disk says too little to tell whether this is the same one",
            cx,
        );
        click("look-at-folder", cx);
        wait_words(
            "Your answer counts until you close Wrensmith or remove the disk",
            cx,
        );
        click("cancel", cx);
    });
}

/// The disk can be back before the app looks, and then only the engine saw that it was away.
#[cfg(unix)]
#[gpui_kit::test]
#[ignore = "it makes a disk"]
fn a_disk_that_only_the_engine_missed_brings_the_question(cx: &mut TestAppContext) {
    let (desk, usual) = prepare(&["misses.bsn"]);
    let stick = Disk::make(Kind::ExFat, 40, &desk.path("one.dmg"), &desk.path("disk")).unwrap();
    let folder = stick.at.join("herd");
    copy(&usual, &folder);
    write(&desk.path("programs/goes-on"), "").unwrap();
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    choose("misses.bsn", window, cx);
    wait_words(
        "its disk says too little to tell whether this is the same one",
        cx,
    );
    wait_id("look-at-folder", cx);
}

/// The disk does not tell one folder from another for good, so the work goes by its path and not along with the project.
#[cfg(unix)]
#[gpui_kit::test]
#[ignore = "it makes a disk"]
fn work_on_a_disk_that_says_little_has_to_be_saved_elsewhere(cx: &mut TestAppContext) {
    let (desk, usual) = prepare(&["herd.bsn"]);
    let stick = Disk::make(Kind::ExFat, 40, &desk.path("one.dmg"), &desk.path("disk")).unwrap();
    let folder = stick.at.join("herd");
    copy(&usual, &folder);
    keep_work(&desk, &folder, "herd.bsn", None);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_work("The game is built", cx);
    let row = "herd.bsn, Not saved yet. Perhaps from another project";
    wait_words(row, cx);
    choose(row, window, cx);
    wait_for("the picture", cx, draws("herd.bsn"));
    rename(&folder, &folder.with_file_name("moved"));
    copy(&usual, &folder);
    activate(window, cx);
    wait_id("look-at-folder", cx);
    wait_words(
        "Wrensmith may not find it again after the project moved",
        cx,
    );
}
