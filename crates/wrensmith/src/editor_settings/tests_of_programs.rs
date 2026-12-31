// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A person chooses the Git and the Cargo that the app starts.

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::tests::{click_name, open, read, says, see, write};
use crate::process::tests::start_app;

#[gpui_kit::test]
fn a_chosen_file_is_saved_shown_and_put_back(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let file = around.path().join("my git");
    std::fs::write(&file, "").unwrap();
    start_app(around.path(), cx);
    let settings = open(cx);
    click_name("Programs", settings, cx);
    click_name("Choose another file: Git", settings, cx);
    let answer = file.clone();
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![answer])
    });
    cx.run_until_parked();
    assert!(read(around.path()).contains("my git"));
    see(settings, cx, |window, _| {
        assert_eq!(window.find_all("source").len(), 1, "Cargo is as it was");
    });
    assert!(says("my git", settings, cx));
    click_name("Put back: Git", settings, cx);
    assert!(!read(around.path()).contains("my git"));
}

#[gpui_kit::test]
fn a_place_that_is_no_full_path_stands_at_its_program(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    write(around.path(), "programs.cargo = \"cargo\"\n");
    start_app(around.path(), cx);
    let settings = open(cx);
    click_name("Programs", settings, cx);
    assert!(says("cargo = \\\"cargo\\\"", settings, cx));
}
