// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

#[cfg(unix)]
use process_wrap::std::ProcessSession;
use process_wrap::std::{ChildWrapper, CommandWrap};
#[cfg(windows)]
use process_wrap::std::{CreationFlags, JobObject, JobObjectChild, KillOnDrop};

use super::{Channel, Input, Life, Output, PipeWriter};
use crate::environment::Environment;

/// Says exactly what the system has to start. Nothing is looked for any more.
#[derive(Debug)]
pub(crate) struct Blueprint {
    /// The full path of the program.
    pub(crate) program: PathBuf,
    pub(crate) arguments: Vec<OsString>,
    /// All variables that the program gets.
    pub(crate) environment: Environment,
    pub(crate) folder: PathBuf,
    pub(crate) input: Input,
    pub(crate) output: Output,
    pub(crate) errors: Output,
}

/// Is a program that was started.
#[derive(Debug)]
pub(crate) struct Started {
    pub(crate) life: Arc<Life>,
    pub(crate) input: Option<PipeWriter>,
    pub(crate) output: Channel,
    pub(crate) errors: Channel,
}

/// Starts a program that can be ended with everything that it starts.
///
/// `on_change` runs in another thread each time the program gets further.
pub(crate) fn spawn(
    blueprint: Blueprint,
    on_change: Box<dyn Fn() + Send + Sync>,
) -> io::Result<Started> {
    if !blueprint.program.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a program needs a full path",
        ));
    }
    // The thread comes first. Without it nobody would wait for the program.
    let (to_thread, from_here) = mpsc::sync_channel::<(Arc<Life>, Box<dyn ChildWrapper>)>(1);
    thread::Builder::new()
        .name("program".into())
        .spawn(move || {
            if let Ok((life, child)) = from_here.recv() {
                life.follow(Some(child));
            }
        })?;

    #[cfg(windows)]
    let taskkill = crate::environment::folder_of_windows(&blueprint.environment)
        .join(r"System32\taskkill.exe");
    let (output, errors) = (blueprint.output, blueprint.errors);
    let mut child = command(blueprint).spawn()?;
    let input = child.stdin().take().map(PipeWriter);
    let output_pipe = child.stdout().take().map(boxed);
    let errors_pipe = child.stderr().take().map(boxed);
    let id = child.id();

    #[cfg(unix)]
    let life = {
        let mark = crate::ending::one(id).map(|row| row.mark);
        Life::new(id, crate::ending::Kin::new(id, true, mark), on_change)
    };
    #[cfg(windows)]
    let life = {
        let outer: &dyn std::any::Any = child.as_ref();
        let Some(job) = outer.downcast_ref::<JobObjectChild>() else {
            child.start_kill()?;
            return Err(io::Error::other("the program has no job object"));
        };
        let job = job.job_handle().clone();
        Life::new(id, crate::ending::Group { job, taskkill }, on_change)
    };

    let life = Arc::new(life);
    if let Err(mpsc::SendError((_, mut child))) = to_thread.send((Arc::clone(&life), child)) {
        child.start_kill()?;
        return Err(io::Error::other("the thread for the program is gone"));
    }
    let channels = Channel::new(output, output_pipe)
        .and_then(|output| Ok((output, Channel::new(errors, errors_pipe)?)));
    match channels {
        Ok((output, errors)) => Ok(Started {
            life,
            input,
            output,
            errors,
        }),
        Err(error) => {
            life.end(Duration::ZERO).map_err(io::Error::other)?;
            Err(error)
        }
    }
}

fn boxed(pipe: impl Read + Send + 'static) -> Box<dyn Read + Send> {
    Box::new(pipe)
}

#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that starts programs"
)]
fn command(blueprint: Blueprint) -> CommandWrap {
    let mut command = std::process::Command::new(blueprint.program);
    let pipe = |wanted: Output| match wanted {
        Output::Ignore => Stdio::null(),
        Output::Keep { .. } | Output::Direct => Stdio::piped(),
    };
    command
        .args(blueprint.arguments)
        .env_clear()
        .envs(blueprint.environment.iter())
        .current_dir(blueprint.folder)
        .stdin(match blueprint.input {
            Input::Nothing => Stdio::null(),
            Input::Open => Stdio::piped(),
        })
        .stdout(pipe(blueprint.output))
        .stderr(pipe(blueprint.errors));
    let mut command = CommandWrap::from(command);
    #[cfg(unix)]
    command.wrap(ProcessSession);
    #[cfg(windows)]
    {
        // https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // `KillOnDrop` also tells the job to end when the app is gone.
        command
            .wrap(CreationFlags(CREATE_NO_WINDOW))
            .wrap(KillOnDrop)
            .wrap(JobObject);
    }
    command
}

/// Follows a program that something else started as a child of the app.
///
/// It has to lead a session of its own, and whoever started it collects it.
#[cfg(unix)]
pub(crate) fn adopt(id: u32, on_change: Box<dyn Fn() + Send + Sync>) -> io::Result<Arc<Life>> {
    let mark = crate::ending::one(id).map(|row| row.mark);
    let life = Arc::new(Life::new(
        id,
        crate::ending::Kin::new(id, true, mark),
        on_change,
    ));
    let followed = Arc::clone(&life);
    thread::Builder::new()
        .name("program".into())
        .spawn(move || followed.follow(None))?;
    Ok(life)
}
