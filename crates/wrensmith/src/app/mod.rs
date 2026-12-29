// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Starting and ending the app, and the commands that belong to no other part.

mod commands;
mod edit;
mod help;
pub(crate) mod logo;

use std::error::Error;
use std::process;

use gpui_kit::{App, application, assets::Assets};

use crate::menus::{self, Menus};
use crate::{APP_ID, APP_NAME, MainWindow, about, language, theme, window};

pub(crate) use help::{OpenGuide, OpenLicence, OpenSource, OpenWebsite};

/// The main window could not be opened.
#[derive(Debug, thiserror::Error)]
#[error("the main window could not be opened")]
pub struct StartError(#[source] pub(crate) Box<dyn Error + Send + Sync>);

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

/// Prepares everything that a window needs, and shows the menus.
pub fn start(cx: &mut App) {
    cx.set_app_identity(APP_ID, APP_NAME);
    language::connect(cx);
    gpui_kit::init(cx);
    theme::connect(cx);
    about::connect(cx);
    commands::connect(cx);
    help::connect(cx);
    menus::add(cx, add_items);
    cx.on_window_closed(|cx, _| {
        // The About window alone does not keep the app running.
        let about = about::window_id(cx);
        let mut open = cx.windows().into_iter();
        if open.all(|window| Some(window.window_id()) == about) {
            cx.quit();
        }
    })
    .detach();
}

/// Adds the items of every feature that the app has from the start.
pub fn add_items(menus: &mut Menus) {
    commands::add_items(menus);
    edit::add_items(menus);
    theme::add_items(menus);
    window::add_items(menus);
    help::add_items(menus);
    about::add_items(menus);
}
