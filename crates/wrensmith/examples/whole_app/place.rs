// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A window that a person resized has the same size after a new start.
//!
//! Only a real window shows this. Its frame counts in another way on each system, so a
//! mistake makes it a little larger or smaller at every start.

use std::error::Error;
use std::time::Duration;

use gpui_kit::{AsyncApp, application, assets::Assets, px, size};
use wrensmith_project::{Build, Folders, Surroundings};

use crate::home::Home;

/// Long enough for the app to save the place, half a second after the last move.
const SETTLED: Duration = Duration::from_secs(2);

/// Tells a process of this program to resize the window, or only to open it.
pub(crate) const RESIZE: &str = "resize";
pub(crate) const REOPEN: &str = "reopen";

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

/// Opens the main window, and prints its size when nothing moves any more.
#[expect(
    clippy::disallowed_methods,
    reason = "windows have their size in pixels"
)]
#[expect(clippy::print_stdout, reason = "the other process reads it")]
pub(crate) fn open(resizes: bool) {
    application().with_assets(Assets).run(move |cx| {
        wrensmith::start(cx);
        let Ok(folders) = Folders::find(Build::current(), &Surroundings::current()) else {
            return cx.quit();
        };
        wrensmith::open_in(&folders, cx);
        cx.spawn(async move |cx: &mut AsyncApp| {
            cx.background_executor().timer(SETTLED).await;
            let window = cx.update(|cx| cx.windows().first().copied());
            if let Some(window) = window {
                if resizes {
                    let small = size(px(820.), px(520.));
                    drop(window.update(cx, |_, window, _| window.resize(small)));
                    cx.background_executor().timer(SETTLED).await;
                }
                let measured = window.update(cx, |_, window, _| window.window_bounds());
                if let Ok(measured) = measured {
                    let size = measured.get_bounds().size;
                    println!("{} by {}", size.width, size.height);
                }
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
