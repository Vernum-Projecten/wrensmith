// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Signals that ask the app to end, such as at the end of a session on Linux.
//!
//! Without this they would end the process at once, and the next start would call it a crash.

use std::io;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use gpui_kit::App;
use signal_hook::consts::signal::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use signal_hook::low_level::emulate_default_handler;
use wrensmith_desktop::run::Run;

/// How long the interface gets to end the app in its own way.
const PATIENCE: Duration = Duration::from_secs(4);

/// Ends the app in an orderly way when a signal asks for it.
pub(super) fn listen(run: Option<Arc<Run>>, cx: &App) {
    let (ask, asked) = async_channel::bounded(1);
    let wait = move || {
        // Later signals do nothing, so that the first one gets its time.
        let signal =
            Signals::new([SIGHUP, SIGINT, SIGTERM]).map(|mut signals| signals.forever().next());
        if let Ok(Some(signal)) = signal {
            match ask.try_send(()) {
                // The interface only misses it when the app ends already.
                Ok(()) | Err(_) => {}
            }
            thread::sleep(PATIENCE);
            end_without_the_interface(signal, run.as_deref());
        }
    };
    if let Err(error) = thread::Builder::new()
        .name("signals".to_owned())
        .spawn(wait)
    {
        not_heard(&error);
    }
    cx.spawn(async move |cx| {
        if asked.recv().await.is_ok() {
            tracing::info!("the system asked the app to end");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

/// Someone asked for the end, so it is no crash, also when the interface hangs.
fn end_without_the_interface(signal: i32, run: Option<&Run>) {
    tracing::warn!("the interface did not end the app in time");
    if let Some(run) = run
        && let Err(error) = run.end()
    {
        tracing::warn!(%error, "the next start will call this a crash");
    }
    if let Err(error) = emulate_default_handler(signal) {
        not_heard(&error);
    }
}

fn not_heard(error: &io::Error) {
    tracing::warn!(%error, "a signal to end the app does not work");
}
