// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Signals that ask the app to end, such as at the end of a session on Linux.
//!
//! Without this they would end the process at once, and the next start would call it a crash.

use std::io;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use gpui_kit::App;
use signal_hook::consts::signal::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;
use signal_hook::low_level::{emulate_default_handler, signal_name};
use wrensmith_desktop::run::Run;

use super::end::quit;
use crate::tasks;

/// How long the interface gets to end the app in its own way.
const PATIENCE: Duration = Duration::from_secs(4);

/// Ends the app in an orderly way when a signal asks for it.
pub(super) fn listen(run: Option<Arc<Run>>, cx: &mut App) {
    let (ask, asked) = async_channel::bounded(1);
    let wait = move || {
        let wanted = [(SIGHUP, "HUP"), (SIGINT, "INT"), (SIGTERM, "TERM")];
        let wanted = wanted.into_iter().filter(|(_, name)| !is_ignored(name));
        // Later signals do nothing, so that the first one gets its time.
        let signals = Signals::new(wanted.map(|(signal, _)| signal));
        tracing::info!("the app hears signals");
        let signal = signals.map(|mut signals| signals.forever().next());
        if let Ok(Some(signal)) = signal {
            match ask.try_send(signal) {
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
    let task = cx.spawn(async move |cx| {
        if let Ok(signal) = asked.recv().await {
            let signal = signal_name(signal).unwrap_or("of another kind");
            tracing::info!("the app ends by the signal {signal}");
            cx.update(quit);
        }
    });
    tasks::keep(task, cx);
}

/// Whether the program that started us asked to ignore this signal, as `nohup` does.
///
/// Rust can only ask the system with unsafe code. A process passes this on to those it
/// starts, so a shell that sends itself the signal shows it by staying alive.
/// NOTE: POSIX.1-2024, exec and kill; an ignored signal stays ignored in the new program.
#[expect(
    clippy::disallowed_types,
    reason = "this shell of the system has to inherit what our own start was told to ignore"
)]
fn is_ignored(name: &str) -> bool {
    let shell = Command::new("/bin/sh")
        .args(["-c", &format!("kill -{name} $$")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    shell.is_ok_and(|status| status.success())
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
