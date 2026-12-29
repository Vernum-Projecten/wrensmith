// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Wrensmith app: its windows, panels and menus.

mod main_window;

use std::error::Error;
use std::process;

use gpui_kit::{App, application, assets::Assets};

pub use main_window::MainWindow;

/// The permanent id of the app on every system (ADR 0028).
pub const APP_ID: &str = "eu.wrensmith.Wrensmith";

/// The main window could not be opened.
#[derive(Debug, thiserror::Error)]
#[error("the main window could not be opened")]
pub struct StartError(#[source] Box<dyn Error + Send + Sync>);

/// Starts the app.
///
/// On macOS the system ends the process when the app quits, so nothing after this call can
/// be relied on. An app whose first window cannot be opened would keep running unseen, so
/// it stops the process with an error.
pub fn run() {
    application().with_assets(Assets).run(|cx| {
        start(cx);
        let opening = MainWindow::open(cx);
        cx.spawn(async move |_| {
            if let Err(error) = opening.await {
                stop(&error);
            }
        })
        .detach();
    });
}

#[expect(
    clippy::exit,
    clippy::print_stderr,
    reason = "there is no window to show the error in, and quitting would report success on macOS"
)]
fn stop(error: &StartError) -> ! {
    match error.source() {
        Some(cause) => eprintln!("{error}: {cause}"),
        None => eprintln!("{error}"),
    }
    process::exit(1)
}

/// Prepares everything that a window needs.
pub fn start(cx: &mut App) {
    gpui_kit::init(cx);
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}
