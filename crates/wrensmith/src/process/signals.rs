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
use signal_hook::low_level::{emulate_default_handler, signal_name};
use wrensmith_desktop::run::Run;

use super::end::quit_for_the_system;
use crate::tasks;

/// How long the interface gets to end the app in its own way.
const PATIENCE: Duration = Duration::from_secs(4);

/// Ends the app in an orderly way when a signal asks for it.
pub(super) fn listen(run: Option<Arc<Run>>, cx: &mut App) {
    let (ask, asked) = async_channel::bounded(1);
    let wait = move || {
        let ignored = ignored().unwrap_or_else(|| {
            tracing::warn!("the system does not say which signals are ignored");
            0
        });
        let wanted = [SIGHUP, SIGINT, SIGTERM];
        let wanted = wanted.into_iter().filter(|it| !holds(ignored, *it));
        // Later signals do nothing, so that the first one gets its time.
        let signals = Signals::new(wanted);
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
            cx.update(quit_for_the_system);
        }
    });
    tasks::keep(task, cx);
}

/// Returns the signals that this process ignores, one bit for each, the first signal lowest.
///
/// The program that starts us can ask for it, as `nohup` does.
/// NOTE: POSIX.1-2024, exec; an ignored signal stays ignored in the new program.
#[cfg(target_os = "macos")]
fn ignored() -> Option<u64> {
    let own = i32::try_from(std::process::id()).ok()?;
    let process = libproc::proc_pid::kproc_info_raw(own).ok()?;
    Some(process.kp_proc.p_sigignore.into())
}

/// Returns the signals that this process ignores, one bit for each, the first signal lowest.
///
/// The program that starts us can ask for it, as `nohup` does.
/// NOTE: `proc_pid_status(5)`, `SigIgn`; POSIX.1-2024, exec; it stays so in a new program.
#[cfg(not(target_os = "macos"))]
fn ignored() -> Option<u64> {
    ignored_in(&std::fs::read_to_string("/proc/self/status").ok()?)
}

/// Finds the ignored signals in what Linux says about a process.
#[cfg(any(test, not(target_os = "macos")))]
fn ignored_in(status: &str) -> Option<u64> {
    let mut lines = status.lines();
    let bits = lines.find_map(|line| line.strip_prefix("SigIgn:"))?;
    u64::from_str_radix(bits.trim(), 16).ok()
}

/// Whether a signal is one of these. The first signal has the number 1.
fn holds(signals: u64, signal: i32) -> bool {
    let place = u32::try_from(signal).ok().and_then(|it| it.checked_sub(1));
    let rest = place.and_then(|place| signals.checked_shr(place));
    rest.is_some_and(|rest| rest & 1 == 1)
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

#[cfg(test)]
mod tests {
    use std::{env, thread};

    use signal_hook::consts::signal::{SIGHUP, SIGINT, SIGTERM};

    use super::{holds, ignored, ignored_in};

    /// The text of a real process, with SIGHUP and SIGTERM ignored.
    #[test]
    fn linux_names_the_ignored_signals() {
        let status = "Name:\tsleep\nSigBlk:\tffffffffffffffff\nSigIgn:\t0000000000004001\nSigCgt:\t0000000000000000\n";
        let ignored = ignored_in(status).unwrap();
        assert!(holds(ignored, SIGHUP) && holds(ignored, SIGTERM));
        assert!(!holds(ignored, SIGINT) && !holds(ignored, 0) && !holds(ignored, 65));
        assert_eq!(ignored_in("Name:\tsleep\n"), None);
    }

    /// The test starts itself once more, as `nohup` starts a program.
    #[expect(clippy::disallowed_types, reason = "a test starts itself once more")]
    #[test]
    fn a_signal_that_the_starting_program_ignored_is_known() {
        const INSIDE: &str = "WRENSMITH_TEST_IGNORES";
        if env::var_os(INSIDE).is_some() {
            let ignored = ignored().unwrap();
            assert!(holds(ignored, SIGHUP) && holds(ignored, SIGTERM));
            assert!(!holds(ignored, signal_hook::consts::signal::SIGUSR1));
            return;
        }
        let name = thread::current().name().unwrap().to_owned();
        let ended = std::process::Command::new("/bin/sh")
            .args(["-c", "trap '' HUP TERM; exec \"$0\" \"$@\""])
            .arg(env::current_exe().unwrap())
            .args([name.as_str(), "--exact"])
            .env(INSIDE, "")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ended.stdout);
        assert!(
            ended.status.success() && said.contains("1 passed"),
            "{said}"
        );
    }
}
