// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write as _};
use std::os::fd::RawFd;

use super::order::{Order, READY, UNKNOWN, VERSION};

/// The number of the file with the order.
pub(super) const ORDER: RawFd = 3;
/// The number of the file for the answer.
pub(super) const ANSWER: RawFd = 4;

/// Reads an order of the app and becomes the program that it names.
///
/// It only comes back when that failed, and then the app knows why.
pub(crate) fn become_program(version: Option<OsString>) {
    let (Ok(order), Ok(mut answer)) = (
        File::open(format!("/dev/fd/{ORDER}")),
        File::options()
            .write(true)
            .open(format!("/dev/fd/{ANSWER}")),
    ) else {
        // Nobody asked for this from inside the app.
        return;
    };
    // The program may not get them. The standard library closes the ones that it opened.
    if nix::unistd::close(ORDER)
        .and(nix::unistd::close(ANSWER))
        .is_err()
    {
        return;
    }
    let failed = if version.is_some_and(|version| version == VERSION) {
        Order::read(order).and_then(|order| follow(order, &mut answer))
    } else {
        answer.write_all(&[UNKNOWN])
    };
    // NOTE: an app that is gone does not need to know it.
    drop(failed);
}

/// Becomes the program, or says why not.
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
fn follow(order: Order, answer: &mut File) -> io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    let mut command = std::process::Command::new(order.program);
    command
        .args(order.arguments)
        // macOS takes some variables away from the app, and the app adds one when it loads.
        .env_clear()
        .envs(order.environment);
    let there = std::env::set_current_dir(order.folder);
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
            follow(order(app), &mut to).expect("an answer");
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
