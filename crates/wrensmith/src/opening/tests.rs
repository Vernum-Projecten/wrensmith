// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use gpui_kit::TestAppContext;

use super::{SHOWS_AFTER, open_all, the};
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
