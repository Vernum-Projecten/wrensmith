// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Opens the real main window and the About window, waits until both have drawn, changes the
//! language, and closes the About window.
//!
//! CI runs this on Windows, macOS and Linux. It fails when a step takes longer than thirty
//! seconds, or when closing the About window ends the app.

use std::cell::Cell;
use std::process;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{AnyWindowHandle, App, AsyncApp, application, assets::Assets};
use wrensmith::{About, CloseWindow, MainWindow};

const LIMIT: Duration = Duration::from_secs(30);
const STEP: Duration = Duration::from_millis(50);
const FRAMES: u32 = 3;

fn main() {
    application().with_assets(Assets).run(|cx| {
        wrensmith::start(cx);
        // Quitting would end the process with success on macOS, whatever was drawn.
        cx.on_app_quit(|_| {
            process::exit(2);
            #[expect(unreachable_code, reason = "GPUI wants a future here")]
            async {}
        })
        .detach();
        MainWindow::open(cx).detach();
        cx.spawn(async move |cx| {
            process::exit(i32::from(!both_windows_work(cx).await));
        })
        .detach();
    });
}

async fn both_windows_work(cx: &mut AsyncApp) -> bool {
    if !until(cx, |cx| cx.windows().len() == 1).await {
        return false;
    }
    let Some(main) = cx.update(|cx| cx.windows().first().copied()) else {
        return false;
    };
    if !draws(cx, main).await {
        return false;
    }
    cx.update(|cx| cx.dispatch_action(&About));
    if !until(cx, |cx| cx.windows().len() == 2).await {
        return false;
    }
    let about = cx.update(|cx| cx.windows().into_iter().find(|window| *window != main));
    let Some(about) = about else {
        return false;
    };
    if !draws(cx, about).await {
        return false;
    }
    // A release has no test language, and changes to the one it has.
    let language = if cfg!(debug_assertions) {
        "en-XA"
    } else {
        "en"
    };
    let changed = cx.update(|cx| wrensmith::set_language(language, cx));
    if changed.is_err() || !draws(cx, main).await || !draws(cx, about).await {
        return false;
    }
    let asked = about.update(cx, |_, window, cx| {
        window.dispatch_action(Box::new(CloseWindow), cx);
    });
    asked.is_ok() && until(cx, |cx| cx.windows() == [main]).await && draws(cx, main).await
}

/// Waits until a window has drawn a few more frames.
async fn draws(cx: &mut AsyncApp, window: AnyWindowHandle) -> bool {
    let count = Rc::new(Cell::new(0));
    until(cx, |cx| {
        let next = Rc::clone(&count);
        let asked = window.update(cx, |_, window, _| {
            window.on_next_frame(move |_, _| next.set(next.get() + 1));
        });
        asked.is_ok() && count.get() >= FRAMES
    })
    .await
}

async fn until(cx: &mut AsyncApp, mut done: impl FnMut(&mut App) -> bool) -> bool {
    let mut waited = Duration::ZERO;
    while waited < LIMIT {
        if cx.update(&mut done) {
            return true;
        }
        cx.background_executor().timer(STEP).await;
        waited += STEP;
    }
    false
}
