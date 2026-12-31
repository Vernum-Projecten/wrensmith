// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Another folder takes the place of an open project.

use std::fs;

use gpui_kit::TestAppContext;

use crate::desk::write;
use crate::person::*;
use crate::scenes::{choose, draws, open_and_trust, prepare, starts};

#[gpui_kit::test]
fn the_engine_does_not_start_for_a_folder_that_took_the_place(cx: &mut TestAppContext) {
    let (desk, folder) = prepare(&["island.bsn"]);
    start(&desk, cx);
    let window = open_and_trust(&folder, cx);
    wait_words("island.bsn", cx);
    let ours = folder.with_file_name("ours");
    fs::rename(&folder, &ours).unwrap();
    write(&folder.join("assets/island.bsn"), "").unwrap();
    choose("island.bsn", window, cx);
    wait_words("The 3D view does not run", cx);
    assert!(starts(&desk).is_empty(), "no engine");
    // It is the old one again.
    fs::remove_dir_all(&folder).unwrap();
    fs::rename(&ours, &folder).unwrap();
    click("start-again", cx);
    wait_for("the picture", cx, draws("island.bsn"));
}
