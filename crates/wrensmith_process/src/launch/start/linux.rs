// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::os::fd::OwnedFd;

use process_wrap::std::{CommandWrap, ProcessSession};

use super::hand_over::hand_over;
use super::order::{IN_TERMINAL, order};
use super::{Process, boxed, command};
use crate::guard::BECOMES;
use crate::launch::{App, Blueprint, PipeWriter};

/// Starts a process that leads a session of its own.
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
pub(in crate::launch) fn start(
    blueprint: &Blueprint,
    app: &App,
    terminal: Option<&OwnedFd>,
) -> io::Result<Process> {
    if let Some(terminal) = terminal {
        return in_terminal(blueprint, app, terminal);
    }
    let mut child = CommandWrap::from(command(blueprint))
        .wrap(ProcessSession)
        .spawn()?;
    Ok(Process {
        id: child.id(),
        input: child.stdin().take().map(PipeWriter),
        output: child.stdout().take().map(boxed),
        errors: child.stderr().take().map(boxed),
    })
}

/// Starts the app in a new process, which takes the terminal and becomes the program.
///
/// A process gets a terminal of its own only by asking for it, after it leads a session. The
/// standard library cannot do that between the start and the program without `unsafe` code.
/// <https://man7.org/linux/man-pages/man2/TIOCSCTTY.2const.html>
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
fn in_terminal(blueprint: &Blueprint, app: &App, terminal: &OwnedFd) -> io::Result<Process> {
    let order = order(std::process::id(), blueprint).written()?;
    let (their_order, our_order) = io::pipe()?;
    let (our_answer, their_answer) = io::pipe()?;
    let mut command = std::process::Command::new(app.place());
    command
        .args([BECOMES, IN_TERMINAL])
        .stdin(their_order)
        .stdout(their_answer)
        .stderr(terminal.try_clone()?);
    let child = CommandWrap::from(command).wrap(ProcessSession).spawn()?;
    let id = child.id();
    // The order that this process gave away holds our copies of its files.
    drop(child);
    hand_over(id, app, order, our_order, our_answer)?;
    Ok(Process {
        id,
        input: None,
        output: None,
        errors: None,
    })
}
