// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The start and the end of the app with real files in a temporary folder.

use std::ffi::OsString;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::{AnyWindowHandle, TestAppContext};
use wrensmith_desktop::start::{self, Request, Start};
use wrensmith_project::{Build, Folders};

use super::asked::Asked;
use super::{AlreadyOpen, Beginning, begin};
use crate::MainWindow;
use crate::messages::Topic;
use crate::messages::tests::open_topics;

/// How long a test waits for another thread.
const LIMIT: Duration = Duration::from_secs(20);

pub(crate) fn folders(around: &Path) -> Folders {
    Folders::inside(around, Build::Release)
}

/// Starts the app as `run` does, with its files in a folder of the test.
pub(crate) fn start_app(around: &Path, cx: &mut TestAppContext) -> AnyWindowHandle {
    start_with(around, &[], cx)
}

fn start_with(around: &Path, arguments: &[&str], cx: &mut TestAppContext) -> AnyWindowHandle {
    // A second start and the log work on threads of their own.
    cx.executor().allow_parking();
    let arguments = arguments.iter().map(OsString::from);
    let Beginning::First(begun) = begin(Some(&folders(around)), arguments) else {
        panic!("another app has this folder");
    };
    cx.update(crate::start);
    cx.update(|cx| begun.connect(cx));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    cx.windows()[0]
}

fn markers(around: &Path) -> usize {
    std::fs::read_dir(around.join("data/runs")).unwrap().count()
}

#[gpui_kit::test]
fn an_orderly_end_leaves_no_trace_of_a_crash(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    assert_eq!(markers(around.path()), 1);
    cx.quit();
    assert_eq!(markers(around.path()), 0);
    // The place is free again, although this process still runs.
    let Beginning::First(_) = begin(Some(&folders(around.path())), []) else {
        panic!("the first app still has its place");
    };
}

#[gpui_kit::test]
fn a_later_start_brings_the_window_forward_and_leaves_its_project(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    assert_eq!(cx.update(|cx| cx.active_window()), None);
    let second = {
        let folders = folders(around.path());
        let project = around.path().join("my game");
        thread::spawn(move || {
            let request = Request::open([project]).unwrap();
            start::start(&folders, &request, LIMIT, |_| {}, |_| {}).unwrap()
        })
    };
    let end = Instant::now() + LIMIT;
    while !second.is_finished() && Instant::now() < end {
        cx.run_until_parked();
        thread::yield_now();
    }
    let second = second.join().unwrap();
    assert!(matches!(second, Start::HandedOver { .. }), "{second:?}");
    assert_eq!(cx.update(|cx| cx.active_window()), Some(cx.windows()[0]));
    let asked = cx.read_global(|asked: &Asked, _| asked.0.clone());
    assert_eq!(asked, [around.path().join("my game")]);
    // Projects cannot be opened yet, and nothing may suggest that they are.
    assert_eq!(open_topics(cx), []);
}

/// An interface that hangs does not take the request, so the second start can say so.
#[gpui_kit::test]
fn a_start_is_only_taken_on_the_interface_thread(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    start_app(around.path(), cx);
    let limit = Duration::from_millis(300);
    let request = Request::default();
    let second = start::start(&folders(around.path()), &request, limit, |_| {}, |_| {}).unwrap();
    assert!(matches!(second, Start::NoAnswer { .. }), "{second:?}");
}

#[gpui_kit::test]
fn the_first_start_keeps_its_project_too(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    let project = around.path().join("game");
    start_with(around.path(), &[project.to_str().unwrap()], cx);
    let asked = cx.read_global(|asked: &Asked, _| asked.0.clone());
    assert_eq!(asked, [project]);
}

#[gpui_kit::test]
fn without_a_home_folder_a_person_can_still_work(cx: &mut TestAppContext) {
    let Beginning::First(begun) = begin(None, []) else {
        panic!("nobody else can have this place");
    };
    cx.update(crate::start);
    cx.update(|cx| begun.connect(cx));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(open_topics(cx), [Topic::Start]);
}

/// A file stands where each folder has to come, so every part of the start fails.
#[gpui_kit::test]
fn one_message_tells_about_every_part_that_failed(cx: &mut TestAppContext) {
    let around = tempfile::tempdir().unwrap();
    for name in ["data", "logs"] {
        std::fs::write(around.path().join(name), "in the way").unwrap();
    }
    let window = start_app(around.path(), cx);
    let end = Instant::now() + LIMIT;
    while open_topics(cx).is_empty() && Instant::now() < end {
        cx.run_until_parked();
        thread::yield_now();
    }
    assert_eq!(open_topics(cx), [Topic::Start]);
    let told = crate::messages::tests::words_of(window, cx);
    for line in [
        "Not everything works",
        "Starting Wrensmith a second time opens a second app.",
        "The next start will not notice a crash of this one.",
        "Windows do not open where they were.",
    ] {
        assert!(told.iter().any(|text| text == line), "{line}: {told:?}");
    }
}

#[test]
fn an_app_that_does_not_answer_is_no_reason_to_open_a_second_one() {
    let around = tempfile::tempdir().unwrap();
    let folders = folders(around.path());
    let hangs = |incoming| {
        thread::park_timeout(LIMIT);
        drop(incoming);
    };
    let first = start::start(&folders, &Request::default(), LIMIT, |_| {}, hangs).unwrap();
    let Beginning::AlreadyOpen(why) = begin(Some(&folders), []) else {
        panic!("this process did not see the first one");
    };
    assert_eq!(why, AlreadyOpen::NoAnswer);
    drop(first);
}
