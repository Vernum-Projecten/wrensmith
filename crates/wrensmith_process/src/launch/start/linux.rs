// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::Path;

use process_wrap::std::{CommandWrap, ProcessSession};

use super::{Process, boxed, command};
use crate::launch::{Blueprint, PipeWriter};

/// Starts a process that leads a session of its own.
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
pub(in crate::launch) fn start(blueprint: &Blueprint, _app: &Path) -> io::Result<Process> {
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
