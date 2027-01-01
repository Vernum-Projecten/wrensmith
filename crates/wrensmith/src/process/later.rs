// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A second start brings this app to the front.

use async_channel::Receiver;
use gpui_kit::{AnyWindowHandle, App};
use wrensmith_desktop::start::{Incoming, Request};

use super::asked;
use super::end::is_quitting;
use crate::tasks;

/// Lets the first app come to the front, just before this process hands over.
///
/// Windows gives this right to the process that the user just started, and that one passes it
/// on. macOS and X11 do not ask for it.
#[cfg_attr(
    not(windows),
    expect(clippy::missing_const_for_fn, reason = "it does something on Windows")
)]
pub(super) fn allow_to_come_forward(process: u32) {
    #[cfg(windows)]
    allow(Some(process));
    #[cfg(not(windows))]
    let _: u32 = process;
}

/// Lets the app that starts after this one come to the front. Nobody knows its number yet, so it holds for the
/// next program that asks.
#[cfg_attr(
    not(windows),
    expect(clippy::missing_const_for_fn, reason = "it does something on Windows")
)]
pub(super) fn allow_the_next_one_to_come_forward() {
    #[cfg(windows)]
    allow(None);
}

#[cfg(windows)]
fn allow(process: Option<u32>) {
    // NOTE: Microsoft, AllowSetForegroundWindow; when it is refused, the taskbar button of the
    // other app blinks instead, and no log is open at a second start.
    match winsafe::AllowSetForegroundWindow(process) {
        Ok(()) | Err(_) => {}
    }
}

/// Takes the requests of later starts, one after the other, on the interface thread.
pub(super) fn listen(later: Receiver<Incoming>, cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        while let Ok(incoming) = later.recv().await {
            cx.update(|cx| take(incoming, cx));
        }
    });
    tasks::keep(task, cx);
}

fn take(incoming: Incoming, cx: &mut App) {
    if is_quitting(cx) {
        // The other process hears that this one ends, and then becomes the first.
        return drop(incoming);
    }
    // Nothing when the other process stopped waiting. It told the person so itself.
    let Some(request) = incoming.take() else {
        return;
    };
    tracing::info!("a later start handed over");
    open(&request, cx);
}

/// Comes to the front, and opens what a person asked for outside the app.
pub(super) fn open(request: &Request, cx: &mut App) {
    come_forward(cx);
    asked::open(request, cx);
}

/// Brings the window that a person used last to the front.
pub(crate) fn come_forward(cx: &mut App) {
    cx.activate(true);
    // On Windows GPUI presses Alt for this, which a window in front would hear.
    if cx.active_window().is_none()
        && let Some(window) = last_used(cx)
    {
        // NOTE: no specification governs this: our own design. A window that closes at this
        // moment cannot come forward.
        drop(window.update(cx, |_, window, _| window.activate_window()));
    }
}

fn last_used(cx: &App) -> Option<AnyWindowHandle> {
    let front = cx.window_stack().and_then(|all| all.first().copied());
    front.or_else(|| cx.windows().first().copied())
}
