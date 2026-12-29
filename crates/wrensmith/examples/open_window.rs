// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Opens the real main window, waits until it has drawn, and closes it.
//!
//! CI runs this on Windows, macOS and Linux. It fails when no window has drawn after
//! thirty seconds.

use std::cell::Cell;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{application, assets::Assets};
use wrensmith::MainWindow;

const LIMIT: Duration = Duration::from_secs(30);
const FRAMES: u32 = 3;

fn main() -> ExitCode {
    let drawn = Rc::new(Cell::new(0));
    let count = Rc::clone(&drawn);
    application().with_assets(Assets).run(move |cx| {
        wrensmith::start(cx);
        MainWindow::open(cx).detach();
        cx.spawn(async move |cx| {
            let step = Duration::from_millis(50);
            let mut waited = Duration::ZERO;
            let mut closed = false;
            while count.get() < FRAMES && waited < LIMIT && !closed {
                cx.background_executor().timer(step).await;
                waited += step;
                cx.update(|cx| {
                    for window in cx.windows() {
                        let count = Rc::clone(&count);
                        closed |= window
                            .update(cx, |_, window, _| {
                                window.on_next_frame(move |_, _| count.set(count.get() + 1));
                            })
                            .is_err();
                    }
                });
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    if drawn.get() >= FRAMES {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
