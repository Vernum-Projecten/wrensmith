// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A window that a person resized has the same place and size after a new start.
//!
//! Only a real window shows this. Its frame counts in another way on each system, so a
//! mistake makes it a little larger or smaller at every start.

use std::error::Error;
use std::time::Instant;

use gpui_kit::{AsyncApp, Bounds, Pixels, application, px, size};
use wrensmith_project::{Build, Folders, Surroundings};

use crate::home::Home;
use crate::{LIMIT, STEP};

/// A window that did not move for so many looks stands still. That is longer than the app
/// waits before it saves the place.
const LOOKS: usize = 20;

/// Tells a process of this program to resize the window, or only to open it.
pub(crate) const RESIZE: &str = "resize";
pub(crate) const REOPEN: &str = "reopen";

/// Waits until the window is open and stands still, and returns where that is.
async fn until_still(cx: &mut AsyncApp) -> Option<Bounds<Pixels>> {
    let start = Instant::now();
    let (mut last, mut same) = (None, 0);
    while start.elapsed() < LIMIT {
        cx.background_executor().timer(STEP).await;
        let now = cx.update(|cx| {
            let window = cx.windows().first().copied()?;
            let bounds = window.update(cx, |_, window, _| window.window_bounds());
            Some(bounds.ok()?.get_bounds())
        });
        same = if now.is_some() && now == last {
            same + 1
        } else {
            0
        };
        if same == LOOKS {
            return now;
        }
        last = now;
    }
    None
}

/// Compares the window of two processes.
pub(crate) fn check(home: &Home) -> Result<(), Box<dyn Error>> {
    let sizes = [RESIZE, REOPEN].map(|part| home.app_as(part).output());
    let [resized, reopened] = sizes;
    let read = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).trim().to_owned();
    let (resized, reopened) = (read(resized?.stdout), read(reopened?.stdout));
    if resized.is_empty() || resized != reopened {
        return Err(format!("the window was {resized}, and opens again with {reopened}").into());
    }
    Ok(())
}

/// Opens the main window, and prints where it is when nothing moves any more.
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
#[expect(clippy::print_stdout, reason = "the other process reads it")]
pub(crate) fn open(resizes: bool) {
    application().with_assets(wrensmith::Icons).run(move |cx| {
        wrensmith::start(cx);
        let Ok(folders) = Folders::find(Build::current(), &Surroundings::current()) else {
            return cx.quit();
        };
        wrensmith::open_in(&folders, cx);
        cx.spawn(async move |cx: &mut AsyncApp| {
            let mut place = until_still(cx).await;
            if resizes && let Some(first) = place {
                // Nobody can make it smaller than the smallest size. In CI no window manager holds to that.
                let more = size(px(20.), px(20.));
                let small = wrensmith::MainWindow::smallest_size() + more;
                cx.update(|cx| {
                    for window in cx.windows() {
                        drop(window.update(cx, |_, window, _| window.resize(small)));
                    }
                });
                // The new size can come a moment later, so the old one does not count.
                let start = Instant::now();
                while place == Some(first) && start.elapsed() < LIMIT {
                    place = until_still(cx).await;
                }
            }
            if let Some(place) = place {
                // Wayland tells no window where it is, so there both say the same.
                let Bounds { origin, size } = place;
                let (x, y) = (origin.x, origin.y);
                println!("{} by {} at {x}, {y}", size.width, size.height);
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
