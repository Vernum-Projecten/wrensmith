// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Wrensmith app: its windows, panels and menus.

mod main_window;

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use gpui_kit::{App, application, assets::Assets};

pub use main_window::MainWindow;

/// The permanent id of the app on every system (ADR 0028).
pub const APP_ID: &str = "eu.wrensmith.Wrensmith";

/// The main window could not be opened.
#[derive(Debug, thiserror::Error)]
#[error("the main window could not be opened")]
pub struct StartError(#[source] Box<dyn Error + Send + Sync>);

/// Starts the app, and returns when it closes.
///
/// # Errors
///
/// Returns an error when the first window cannot be opened. An app without a window would
/// keep running unseen.
pub fn run() -> Result<(), StartError> {
    let outcome = Rc::new(RefCell::new(Ok(())));
    let result = Rc::clone(&outcome);
    application().with_assets(Assets).run(move |cx| {
        start(cx);
        let opening = MainWindow::open(cx);
        cx.spawn(async move |cx| {
            let opened = opening.await;
            if opened.is_err() {
                *result.borrow_mut() = opened;
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    outcome.replace(Ok(()))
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
