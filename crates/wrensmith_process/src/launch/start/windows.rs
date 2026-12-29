// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::io;
use std::path::Path;

use process_wrap::std::{CommandWrap, CreationFlags, JobObject, KillOnDrop};

use super::{Process, boxed, command};
use crate::launch::{Blueprint, PipeWriter};

/// Starts a process in a job that ends with the app.
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
pub(in crate::launch) fn start(blueprint: &Blueprint, _app: &Path) -> io::Result<Process> {
    // https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = CommandWrap::from(command(blueprint))
        .wrap(CreationFlags(CREATE_NO_WINDOW))
        // `KillOnDrop` also tells the job to end when the app is gone.
        .wrap(KillOnDrop)
        .wrap(JobObject)
        .spawn()?;
    Ok(Process {
        id: child.id(),
        input: child.stdin().take().map(PipeWriter),
        output: child.stdout().take().map(boxed),
        errors: child.stderr().take().map(boxed),
        child,
    })
}
