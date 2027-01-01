// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write as _};
use std::os::fd::RawFd;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signal_hook::consts::{SIGCHLD, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGTTIN, SIGTTOU};

use super::order::{AROUND, Form, HERE, Order, READY, UNKNOWN};

/// The number of the file with the order.
pub(super) const ORDER: RawFd = 3;
/// The number of the file for the answer.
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
    let failed = match Form::of(&version) {
        Some(form) => wait_and_follow(form, order, &mut answer),
        None => answer.write_all(&[UNKNOWN]),
    };
    // NOTE: an app that is gone does not need to know it.
    drop(failed);
}

fn wait_and_follow(form: Form, order: File, answer: &mut File) -> io::Result<()> {
    if form.says_here {
        answer.write_all(&[HERE])?;
    }
    // When nobody wants the program any more, this ends here.
    follow(Order::read(order)?, answer, form)
}

/// Returns the order and the place for the answer. The program will not get them.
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

/// Becomes the program, or says why not.
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
fn follow(order: Order, answer: &mut File, form: Form) -> io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    let mut command = std::process::Command::new(order.program);
    command
        .args(order.arguments)
        // macOS takes some variables away from the app, and the app adds one when it loads.
        .env_clear()
        .envs(order.environment);
    let there = std::env::set_current_dir(order.folder).and_then(|()| {
        if form.in_terminal {
            take_terminal()
        } else {
            Ok(())
        }
    });
    // Nobody would end the program when the app is gone. This comes as late as it can.
    if std::os::unix::process::parent_id() != order.app {
        return Ok(());
    }
    answer.write_all(&[READY])?;
    let (error, is_around) = match there {
        Ok(()) => (command.exec(), false),
        Err(error) => (error, true),
    };
    let number = error
        .raw_os_error()
        .unwrap_or(rustix::io::Errno::INVAL.raw_os_error());
    answer.write_all(&number.to_ne_bytes())?;
    if is_around && form.says_here {
        answer.write_all(&[AROUND])?;
    }
    Ok(())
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
    use std::os::fd::OwnedFd;

    use super::*;

    /// An update can replace the file of 0.1.0 while that app runs, and it waits for no first word.
    #[test]
    fn only_an_app_that_asks_for_it_hears_that_the_process_is_there() {
        use super::super::order::HERE;
        for (number, first) in [("1", &[][..]), ("3", &[HERE][..])] {
            let (order, mut ours) = io::pipe().expect("a pipe");
            let (mut from, to) = io::pipe().expect("a pipe");
            let [order, mut to] =
                [order.into(), to.into()].map(|it: std::os::fd::OwnedFd| File::from(it));
            // Nobody is its parent with this number, so nothing starts.
            let written = Order {
                app: u32::MAX,
                folder: "/".into(),
                program: "/no/such/program".into(),
                arguments: Vec::new(),
                environment: Vec::new(),
            };
            ours.write_all(&written.written().expect("an order"))
                .expect("a pipe");
            drop(ours);
            let form = Form::of(number.as_ref()).expect("a form");
            wait_and_follow(form, order, &mut to).expect("an answer");
            drop(to);
            let mut answer = Vec::new();
            from.read_to_end(&mut answer).expect("an answer");
            assert_eq!(answer, first, "{number}");
        }
    }

    /// The app was killed after it gave the order, so nobody would end the program.
    #[test]
    fn nothing_starts_for_an_app_that_is_gone() {
        assert_eq!(said(u32::MAX, "/", "3"), b"");
    }

    /// The number of the system stands for the program, unless a sign behind it says something else. An older app
    /// does not know that sign.
    #[test]
    fn a_number_says_whether_it_is_about_the_program() {
        let missing = rustix::io::Errno::NOENT.raw_os_error().to_ne_bytes();
        let parent = std::os::unix::process::parent_id();
        let program = [&[READY], &missing[..]].concat();
        let around = [&program[..], &[AROUND]].concat();
        assert_eq!(said(parent, "/no/such/folder", "3"), around);
        assert_eq!(said(parent, "/no/such/folder", "1"), program);
        assert_eq!(said(parent, "/", "3"), program);
    }

    /// Returns what a process says with an order for a program that does not exist, so it stays itself.
    fn said(app: u32, folder: &str, number: &str) -> Vec<u8> {
        let order = Order {
            app,
            folder: folder.into(),
            program: "/no/such/program".into(),
            arguments: Vec::new(),
            environment: Vec::new(),
        };
        let form = Form::of(number.as_ref()).expect("a form");
        let (mut from, to) = io::pipe().expect("a pipe");
        let mut to = File::from(OwnedFd::from(to));
        follow(order, &mut to, form).expect("an answer");
        drop(to);
        let mut answer = Vec::new();
        from.read_to_end(&mut answer).expect("an answer");
        answer
    }
}
