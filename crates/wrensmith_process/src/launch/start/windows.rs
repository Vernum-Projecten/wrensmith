// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, PipeReader};
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::io::OwnedHandle;
use std::path::Path;

use wrensmith_project::readable;
use wrensmith_windows::{Files, Job, Request};

use super::{Process, boxed, line};
use crate::Environment;
use crate::launch::{App, Blueprint, Input, Output, PipeWriter, Refused};

/// Starts a process that is in a job before it runs. The job ends with the app.
pub(in crate::launch) fn start(blueprint: &Blueprint, _app: &App) -> io::Result<Process> {
    let program = wide(&blueprint.program);
    let arguments: Vec<Vec<u16>> = blueprint
        .arguments
        .iter()
        .map(|argument| argument.encode_wide().collect())
        .collect();
    let is_batch = line::is_batch(&program);
    let (program, line) = if is_batch {
        let shell = crate::environment::folder_of_windows(&blueprint.environment);
        // `cmd.exe` does not know the long form of a path.
        let line = line::of_batch(&wide(&readable(&blueprint.program)), &arguments)?;
        (shell.join(r"System32\cmd.exe"), line)
    } else {
        let line = line::of_program(&program, &arguments)?;
        (blueprint.program.clone(), line)
    };

    let (input, ours) = match blueprint.input {
        Input::Nothing => (nowhere(false)?, None),
        Input::Open => {
            let (theirs, ours) = io::pipe()?;
            (theirs.into(), Some(PipeWriter(ours)))
        }
    };
    let (errors, our_errors) = output(blueprint.errors)?;
    let (output, our_output) = output(blueprint.output)?;
    let job = Job::new()?;
    let started = wrensmith_windows::start(
        &Request {
            program: program.as_os_str(),
            line: &line,
            environment: &block(&blueprint.environment)?,
            // Windows does not take the long form of a path here.
            folder: readable(&blueprint.folder).as_os_str(),
        },
        &Files {
            input,
            output,
            errors,
        },
        &job,
    )
    .map_err(|error| {
        if is_batch {
            // This is about the shell of Windows that reads the file.
            error
        } else {
            io::Error::other(Refused(error))
        }
    })?;
    Ok(Process {
        id: started.id(),
        input: ours,
        output: our_output.map(boxed),
        errors: our_errors.map(boxed),
        started,
        job,
    })
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().collect()
}

/// Returns where the program writes, and where the app reads that.
fn output(wanted: Output) -> io::Result<(OwnedHandle, Option<PipeReader>)> {
    match wanted {
        Output::Ignore => Ok((nowhere(true)?, None)),
        Output::Keep { .. } | Output::Direct => {
            let (ours, theirs) = io::pipe()?;
            Ok((theirs.into(), Some(ours)))
        }
    }
}

/// Opens the file of Windows that is always empty and forgets everything.
fn nowhere(writes: bool) -> io::Result<OwnedHandle> {
    let mut options = File::options();
    let options = options.read(!writes).write(writes);
    Ok(options.open(r"\\.\NUL")?.into())
}

/// Writes the variables in the form of Windows, in the order of their names.
/// <https://learn.microsoft.com/en-us/windows/win32/procthread/changing-environment-variables>
fn block(environment: &Environment) -> io::Result<Vec<u16>> {
    let mut block = Vec::new();
    let mut add = |text: &OsStr, end: u8| {
        let before = block.len();
        block.extend(text.encode_wide());
        if block.iter().skip(before).any(|sign| *sign == 0) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        block.push(end.into());
        Ok(())
    };
    for (name, value) in environment.iter() {
        add(name, b'=')?;
        add(value, 0)?;
    }
    Ok(block)
}
