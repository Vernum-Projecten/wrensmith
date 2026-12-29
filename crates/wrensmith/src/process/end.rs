// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The orderly end of the app.
//!
//! GPUI calls [`end`] for every such end: Quit in the menu, the last window, and log out or
//! shutdown. macOS reports the last two with `applicationWillTerminate`, Windows with
//! `WM_ENDSESSION`, and Linux with a signal or the loss of its display server.

use std::process;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, Global};
use wrensmith_desktop::logs::Logs;
use wrensmith_desktop::run::Run;
use wrensmith_desktop::start::First;

use crate::preferences;
use crate::window::places;

/// How long the end waits for the last choices to be saved. Windows gives an app five
/// seconds at shutdown.
const LAST_SAVES: Duration = Duration::from_secs(2);

/// What has to live as long as the app.
#[derive(Default)]
pub(super) struct Kept {
    pub(super) first: Option<First>,
    pub(super) run: Option<Arc<Run>>,
    pub(super) logs: Option<Logs>,
}

impl Global for Kept {}

pub(super) fn connect(kept: Kept, cx: &mut App) {
    cx.set_global(kept);
    cx.on_app_quit(|cx| {
        end(cx);
        async {}
    })
    .detach();
}

/// Saves what is left and notes that this run ends well. A second call does nothing.
///
/// The process can be gone right after GPUI calls this, so it finishes everything itself.
pub(super) fn end(cx: &mut App) {
    if !cx.has_global::<Kept>() {
        return;
    }
    let Kept { first, run, logs } = cx.remove_global::<Kept>();
    let last = [preferences::save_the_rest(cx), places::save_the_rest(cx)];
    let saved = cx
        .foreground_executor()
        .block_with_timeout(LAST_SAVES, async {
            for save in last.into_iter().flatten() {
                save.await;
            }
        });
    if saved.is_err() {
        tracing::warn!("the last changes were not saved in time");
    }
    if let Some(run) = run
        && let Err(error) = run.end()
    {
        tracing::warn!(%error, "the next start will call this a crash");
    }
    tracing::info!("the app ends");
    // A start that comes now becomes the first, and reads what was just saved.
    drop(first);
    // This writes the last lines.
    drop(logs);
}

/// Ends the process with an error that a person or script can see.
#[expect(
    clippy::exit,
    reason = "quitting would report success on macOS, whatever happened"
)]
pub(crate) fn quit_with(code: i32, cx: &mut App) -> ! {
    end(cx);
    process::exit(code)
}
