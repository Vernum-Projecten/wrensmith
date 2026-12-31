// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, AppContext, Role, TestAppContext, VisualTestContext};

use super::{Request, SHOWS_AFTER, dialog, open_all, the};
use crate::MainWindow;
use crate::messages::tests::{click, has};

/// Longer than this test may take, and it ends when something is wrong.
const LIMIT: Duration = Duration::from_secs(20);

/// Only the look itself waits for the disk. The app goes on, and the person can leave.
#[gpui_kit::test]
fn a_folder_on_a_disk_that_does_not_answer_holds_up_nothing(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let (lets_go, waits) = mpsc::channel::<()>();
    let waits = Mutex::new(waits);
    cx.update(crate::start);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let begun = Instant::now();
    let opening = cx.update(the);
    opening.update(cx, |opening, _| {
        opening.looks = Arc::new(move |_, _, _| {
            // It ends when the test lets go.
            assert!(waits.lock().unwrap().recv_timeout(LIMIT).is_err());
            None
        });
    });
    cx.update(|cx| open_all(vec![PathBuf::from("/far/game")], cx));
    cx.run_until_parked();
    cx.executor().advance_clock(SHOWS_AFTER);
    assert!(has("cancel", window, cx), "the dialog says that it looks");
    click("cancel", window, cx);
    assert!(opening.read_with(cx, |opening, _| opening.now.is_none()));
    assert!(begun.elapsed() < LIMIT, "something waited for the disk");
    drop(lets_go);
}

/// Starts the app and lets no folder answer, so that each one shows that the app looks.
fn start(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(crate::start);
    cx.update(the).update(cx, |opening, _| {
        // No answer is what a look gives that was stopped, so the dialog stays as it is.
        opening.looks = Arc::new(|_, _, _| None);
    });
}

/// Draws a window for a screen reader, which hears of one part that it has the focus. GPUI
/// refuses a second one.
fn dialogs(window: AnyWindowHandle, cx: &mut TestAppContext) -> usize {
    VisualTestContext::from_window(window, cx).simulate_accessibility_activation();
    cx.update_window(window, |_, window, cx| {
        window.render_frame(cx);
        window.find_all_by_role(Role::Dialog).len()
    })
    .unwrap()
}

/// The answer about a folder can come while the start screen still opens for the question.
#[gpui_kit::test]
fn a_question_that_waits_for_its_window_comes_once(cx: &mut TestAppContext) {
    start(cx);
    let opening = cx.update(the);
    opening.update(cx, |opening, cx| {
        opening.add(Request::new(PathBuf::from("/far/game")), cx);
        // The app says that it looks, and then the answer is there.
        dialog::open(cx.entity(), 1, cx);
        dialog::open(cx.entity(), 1, cx);
    });
    cx.run_until_parked();
    assert_eq!(dialogs(cx.windows()[0], cx), 1);
}

/// The start screen only came to say that the app looks, so it goes again. That can be while its
/// window still opens.
#[gpui_kit::test]
fn a_look_that_ends_before_its_window_came_leaves_no_window(cx: &mut TestAppContext) {
    start(cx);
    let opening = cx.update(the);
    opening.update(cx, |opening, cx| {
        opening.add(Request::new(PathBuf::from("/far/game")), cx);
        dialog::open(cx.entity(), 1, cx);
    });
    assert!(cx.windows().is_empty(), "the window did not come yet");
    opening.update(cx, |opening, cx| {
        // As it is while a project has a window.
        opening.closes_home = true;
        opening.finish(cx);
    });
    cx.run_until_parked();
    assert!(cx.windows().is_empty(), "the start screen stayed");
}

/// A dialog fades out while the next one is there already.
#[gpui_kit::test]
fn the_focus_is_in_the_next_question_while_the_last_one_leaves(cx: &mut TestAppContext) {
    start(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let folders = ["/far/one", "/far/two"].map(PathBuf::from);
    cx.update(|cx| open_all(folders.to_vec(), cx));
    cx.run_until_parked();
    cx.executor().advance_clock(SHOWS_AFTER);
    cx.run_until_parked();
    // It has to be there as a whole before it can fade out.
    for _ in 0..10 {
        assert_eq!(dialogs(window, cx), 1);
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
    }
    cx.update(the).update(cx, |opening, cx| {
        opening.finish(cx);
        dialog::open(cx.entity(), 2, cx);
    });
    cx.run_until_parked();
    assert_eq!(dialogs(window, cx), 2, "one of them leaves");
}

/// The person opens a second folder from somewhere else, and has to see what it waits for.
#[gpui_kit::test]
fn the_window_with_the_question_comes_forward_for_a_second_folder(cx: &mut TestAppContext) {
    start(cx);
    cx.update(MainWindow::open).detach();
    cx.run_until_parked();
    let home = cx.windows()[0];
    cx.update(|cx| open_all(vec![PathBuf::from("/far/one")], cx));
    cx.run_until_parked();
    cx.executor().advance_clock(SHOWS_AFTER);
    cx.run_until_parked();
    cx.update(|cx| cx.dispatch_action(&crate::EditorSettings));
    cx.run_until_parked();
    let settings = cx.windows()[1];
    cx.update_window(settings, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| cx.active_window()), Some(settings));
    cx.update(|cx| open_all(vec![PathBuf::from("/far/two")], cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| cx.active_window()), Some(home));
}
