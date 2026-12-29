// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Wrensmith app: its windows, panels and menus.

mod about;
mod app;
mod edit;
mod help;
mod logo;
mod main_window;
pub mod menus;
mod texts;
mod window;

use std::error::Error;
use std::process;

use gpui_kit::base::LayoutDirection;
use gpui_kit::{App, application, assets::Assets};

use menus::Menus;

pub use about::About;
pub use main_window::MainWindow;
pub use window::CloseWindow;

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

/// Prepares everything that a window needs, and shows the menus.
pub fn start(cx: &mut App) {
    cx.set_app_identity(APP_ID, texts::APP_NAME);
    // GPUI Kit would follow the language of the system, which our texts may not have.
    LayoutDirection::from_locale(texts::LANGUAGE).set_global(cx);
    gpui_kit::init(cx);
    about::connect(cx);
    app::connect(cx);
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
    app::add_items(menus);
    edit::add_items(menus);
    window::add_items(menus);
    help::add_items(menus);
    about::add_items(menus);
}
