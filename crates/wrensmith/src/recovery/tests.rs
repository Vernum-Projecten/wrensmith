// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A crash is told once, however many there were.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use gpui_kit::TestAppContext;
use wrensmith_desktop::run::{LostWork, Run, RunId};

use crate::messages::Topic;
use crate::messages::tests::{
    click, file_shown, open_topics, settle, watch_file_manager, words_of,
};
use crate::process::tests::{folders, start_app};

/// Leaves what a run leaves that never came to its end, and returns its name.
fn crashed(around: &Path, minutes: u64, files: &[&str]) -> String {
    let time = SystemTime::UNIX_EPOCH + Duration::from_mins(minutes);
    let id = RunId::new(time, 7);
    drop(Run::begin(&folders(around), id.clone()).unwrap());
    fs::create_dir_all(around.join("logs")).unwrap();
    for file in files {
        fs::write(around.join("logs").join(format!("{id}.{file}")), "").unwrap();
    }
    id.to_string()
}

#[gpui_kit::test]
fn two_crashes_and_a_broken_file_are_told_one_after_the_other(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    crashed(around.path(), 1, &["0001.log"]);
    let newest = crashed(around.path(), 2, &["0001.log", "crash-1.txt"]);
    fs::create_dir_all(around.path().join("settings")).unwrap();
    fs::write(around.path().join("settings/settings.toml"), "[interface").unwrap();
    let window = start_app(around.path(), cx);
    let shown = watch_file_manager(cx);

    assert_eq!(open_topics(cx), [Topic::Settings, Topic::Stopped]);
    assert_eq!(words_of(window, cx)[0], "settings.toml cannot be used");
    click("close-message", window, cx);
    assert_eq!(
        words_of(window, cx),
        [
            "Wrensmith stopped unexpectedly 2 times",
            "A report was saved on this computer. Nothing was sent."
        ]
    );
    click("show-report", window, cx);
    let report = around.path().join(format!("logs/{newest}.crash-1.txt"));
    assert_eq!(file_shown(&shown, cx), report);
    click("close-message", window, cx);
    assert_eq!(open_topics(cx), []);
}

#[gpui_kit::test]
fn a_crash_is_told_until_the_message_is_closed(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    crashed(around.path(), 1, &["0001.log"]);
    let window = start_app(around.path(), cx);
    assert_eq!(
        words_of(window, cx),
        [
            "Wrensmith stopped unexpectedly",
            "A log was saved on this computer. Nothing was sent."
        ]
    );
    cx.quit();
    for (start, told) in [(2, true), (3, false)] {
        let mut next = cx.new_app();
        let window = start_app(around.path(), &mut next);
        settle(&mut next);
        assert_eq!(open_topics(&mut next) == [Topic::Stopped], told, "{start}");
        if told {
            click("close-message", window, &mut next);
        }
        next.quit();
    }
}

#[gpui_kit::test]
fn a_file_that_is_gone_shows_its_folder(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let run = crashed(around.path(), 1, &["0001.log"]);
    let window = start_app(around.path(), cx);
    let shown = watch_file_manager(cx);
    settle(cx);
    fs::remove_file(around.path().join(format!("logs/{run}.0001.log"))).unwrap();
    click("show-log", window, cx);
    assert_eq!(file_shown(&shown, cx), around.path().join("logs"));
}

#[gpui_kit::test]
fn a_run_without_any_file_offers_none(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    crashed(around.path(), 1, &[]);
    let window = start_app(around.path(), cx);
    assert_eq!(
        words_of(window, cx)[1],
        "There is no report about it. Nothing was sent."
    );
    assert!(!crate::messages::tests::has("show-log", window, cx));
}

#[gpui_kit::test]
fn a_run_that_only_lost_a_part_did_not_stop_unexpectedly(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let time = SystemTime::UNIX_EPOCH;
    let run = Run::begin(&folders(around.path()), RunId::new(time, 7)).unwrap();
    run.end_with_problem().unwrap();
    drop(run);
    let window = start_app(around.path(), cx);
    assert_eq!(
        words_of(window, cx)[0],
        "A part of Wrensmith stopped working last time"
    );
}

/// A slow disk can still take the work after the app ended, so nobody says that it is gone.
#[gpui_kit::test]
fn work_that_may_be_kept_is_not_called_lost(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let time = SystemTime::UNIX_EPOCH;
    let run = Run::begin(&folders(around.path()), RunId::new(time, 7)).unwrap();
    let lost = |file: &str, is_sure| LostWork {
        file: file.to_owned(),
        is_sure,
    };
    run.note_lost_work(&[lost("/herd/a.bsn", false)]).unwrap();
    run.end_with_lost_work().unwrap();
    drop(run);
    let window = start_app(around.path(), cx);
    let told = words_of(window, cx);
    assert_eq!(told[0], "Some of your last changes may not be kept");
    assert!(
        told[1].contains("these scenes: a.bsn. Open them"),
        "{told:?}"
    );
    assert!(!told.join(" ").contains("the disk is full"), "{told:?}");
}
