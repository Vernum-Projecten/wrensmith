// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write as _};
#[cfg(target_os = "macos")]
use std::os::fd::RawFd;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signal_hook::consts::{SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGTTIN, SIGTTOU};

use super::order::{IN_TERMINAL, Order, READY, UNKNOWN, VERSION};

/// The number of the file with the order. On Linux it is the input.
#[cfg(target_os = "macos")]
pub(super) const ORDER: RawFd = 3;
/// The number of the file for the answer. On Linux it is the output.
#[cfg(target_os = "macos")]
pub(super) const ANSWER: RawFd = 4;

/// Reads an order of the app and becomes the program that it names.
///
/// It only comes back when that failed, and then the app knows why.
pub(crate) fn become_program(version: Option<OsString>) {
    // Nobody asked for this from inside the app when there are no such files.
    let Some((order, mut answer)) = files() else {
        return;
    };
    let version = version.unwrap_or_default();
    let failed = if version == VERSION || version == IN_TERMINAL {
        Order::read(order).and_then(|order| follow(order, &mut answer, version == IN_TERMINAL))
    } else {
        answer.write_all(&[UNKNOWN])
    };
    // NOTE: an app that is gone does not need to know it.
    drop(failed);
}

/// Returns the order and the place for the answer. The program will not get them.
#[cfg(target_os = "macos")]
fn files() -> Option<(File, File)> {
    let order = File::open(format!("/dev/fd/{ORDER}")).ok()?;
    let answer = File::options()
        .write(true)
        .open(format!("/dev/fd/{ANSWER}"));
    // The standard library closes the ones that it opened.
    nix::unistd::close(ORDER).ok()?;
    nix::unistd::close(ANSWER).ok()?;
    Some((order, answer.ok()?))
}

/// Returns the order and the place for the answer. The terminal takes their place later.
#[cfg(not(target_os = "macos"))]
fn files() -> Option<(File, File)> {
    use std::os::fd::AsFd as _;
    let copy = |file: std::os::fd::BorrowedFd<'_>| file.try_clone_to_owned().ok();
    let order = copy(io::stdin().as_fd())?;
    let answer = copy(io::stdout().as_fd())?;
    Some((order.into(), answer.into()))
}

/// Becomes the program, or says why not.
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
fn follow(order: Order, answer: &mut File, in_terminal: bool) -> io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    let mut command = std::process::Command::new(order.program);
    command
        .args(order.arguments)
        // macOS takes some variables away from the app, and the app adds one when it loads.
        .env_clear()
        .envs(order.environment);
    let there = std::env::set_current_dir(order.folder)
        .and_then(|()| if in_terminal { take_terminal() } else { Ok(()) });
    // Nobody would end the program when the app is gone. This comes as late as it can.
    if std::os::unix::process::parent_id() != order.app {
        return Ok(());
    }
    answer.write_all(&[READY])?;
    let error = match there {
        Ok(()) => command.exec(),
        Err(error) => error,
    };
    let number = error
        .raw_os_error()
        .unwrap_or(rustix::io::Errno::INVAL.raw_os_error());
    answer.write_all(&number.to_ne_bytes())
}

/// Makes the terminal the input and output, and the one terminal of this session.
fn take_terminal() -> io::Result<()> {
    let terminal = rustix::stdio::stderr();
    rustix::process::ioctl_tiocsctty(terminal)?;
    rustix::stdio::dup2_stdin(terminal)?;
    rustix::stdio::dup2_stdout(terminal)?;
    hear_signals_again()
}

/// Gives the program the usual answer to every signal of a terminal.
///
/// An app that a script started with `&` or `nohup` ignores some of them, and so would every program
/// after it. Then Ctrl+C does nothing. A signal that has a handler gets its usual answer back when a
/// process becomes another program.
/// <https://pubs.opengroup.org/onlinepubs/9799919799/functions/exec.html>
fn hear_signals_again() -> io::Result<()> {
    let nobody_looks = Arc::new(AtomicBool::new(false));
    for signal in [
        SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGTTIN, SIGTTOU, SIGCHLD,
    ] {
        signal_hook::flag::register(signal, Arc::clone(&nobody_looks))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use super::*;

    /// The app was killed after it gave the order, so nobody would end the program.
    #[test]
    fn nothing_starts_for_an_app_that_is_gone() {
        let order = |app| Order {
            app,
            folder: "/".into(),
            // This process stays itself, because there is no such program.
            program: "/no/such/program".into(),
            arguments: Vec::new(),
            environment: Vec::new(),
        };
        let answer = |app| {
            let (mut from, to) = io::pipe().expect("a pipe");
            let mut to = File::from(std::os::fd::OwnedFd::from(to));
            follow(order(app), &mut to, false).expect("an answer");
            drop(to);
            let mut answer = Vec::new();
            from.read_to_end(&mut answer).expect("an answer");
            answer
        };
        assert_eq!(answer(u32::MAX), b"");
        let missing = rustix::io::Errno::NOENT.raw_os_error().to_ne_bytes();
        let parent = std::os::unix::process::parent_id();
        assert_eq!(answer(parent), [&[READY], &missing[..]].concat());
    }
}
