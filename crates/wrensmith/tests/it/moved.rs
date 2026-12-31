// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Another folder takes the place of an open project.

use std::fs;
use std::path::Path;

use gpui_kit::TestAppContext;

use crate::desk::write;
use crate::person::*;
use crate::scenes::{choose, draws, open_and_trust, prepare, starts};

/// Windows moves no folder while the app reads something in it. A person tries it again then.
fn move_folder(from: &Path, to: &Path, cx: &mut TestAppContext) {
    wait_so("a folder that can be moved", cx, |_| {
        fs::rename(from, to).is_ok()
    });
}

#[gpui_kit::test]
fn the_engine_does_not_start_for_a_folder_that_took_the_place(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("island.bsn", cx);
    // Cargo writes in the folder until then.
    wait_work("The game is built", cx);
    let ours = folder.with_file_name("ours");
    move_folder(&folder, &ours, cx);
    write(&folder.join("assets/island.bsn"), "").unwrap();
    choose("island.bsn", window, cx);
    wait_words("The 3D view does not run", cx);
    wait_words(
        "Another folder is in the place of this project now. Look at the project, and decide again.",
        cx,
    );
    assert!(starts(&desk).is_empty(), "no engine");
    // It is the old one again.
    let theirs = folder.with_file_name("theirs");
    move_folder(&folder, &theirs, cx);
    move_folder(&ours, &folder, cx);
    click("start-again", cx);
    wait_for("the picture", cx, draws("island.bsn"));
}
