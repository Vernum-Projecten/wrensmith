// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

#[cfg(windows)]
use process_wrap::std::{ChildWrapper, JobObjectChild};

use super::start::start;
use super::{Channel, Input, Life, Output, PipeWriter};
use crate::environment::Environment;

/// Says exactly what the system has to start. Nothing is looked for any more.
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
/// `app` is the program file of the app, which macOS needs for a start: see
/// [`guard::stand_when_asked`](crate::guard::stand_when_asked).
///
/// `on_change` runs in another thread each time the program gets further.
pub(crate) fn spawn(
    blueprint: &Blueprint,
    app: &Path,
    on_change: Box<dyn Fn() + Send + Sync>,
) -> io::Result<Started> {
    if !blueprint.program.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a program needs a full path",
        ));
    }
    // The thread comes first. Without it nobody would wait for the program.
    #[cfg(unix)]
    let (to_thread, from_here) = mpsc::sync_channel::<Arc<Life>>(1);
    #[cfg(windows)]
    let (to_thread, from_here) = mpsc::sync_channel::<(Arc<Life>, Box<dyn ChildWrapper>)>(1);
    thread::Builder::new()
        .name("program".into())
        .spawn(move || {
            #[cfg(unix)]
            if let Ok(life) = from_here.recv() {
                life.follow(true);
            }
            #[cfg(windows)]
            if let Ok((life, child)) = from_here.recv() {
                life.follow(Some(child));
            }
        })?;

    #[cfg(windows)]
    let taskkill = crate::environment::folder_of_windows(&blueprint.environment)
        .join(r"System32\taskkill.exe");
    let (output, errors) = (blueprint.output, blueprint.errors);
    let process = start(blueprint, app)?;

    #[cfg(unix)]
    let life = {
        let mark = crate::ending::one(process.id).map(|row| row.mark);
        let kin = crate::ending::Kin::new(process.id, true, mark);
        Arc::new(Life::new(process.id, kin, on_change))
    };
    #[cfg(windows)]
    let (life, child) = {
        let mut child = process.child;
        let outer: &dyn std::any::Any = child.as_ref();
        let Some(job) = outer.downcast_ref::<JobObjectChild>() else {
            child.start_kill()?;
            return Err(io::Error::other("the program has no job object"));
        };
        let job = job.job_handle().clone();
        let group = crate::ending::Group { job, taskkill };
        (Arc::new(Life::new(process.id, group, on_change)), child)
    };

    #[cfg(unix)]
    let followed = to_thread.send(Arc::clone(&life)).is_ok();
    #[cfg(windows)]
    let followed = match to_thread.send((Arc::clone(&life), child)) {
        Ok(()) => true,
        Err(mpsc::SendError((_, mut child))) => {
            child.start_kill()?;
            false
        }
    };
    if !followed {
        #[cfg(unix)]
        life.end(Duration::ZERO).map_err(io::Error::other)?;
        return Err(io::Error::other("the thread for the program is gone"));
    }
    let channels = Channel::new(output, process.output)
        .and_then(|output| Ok((output, Channel::new(errors, process.errors)?)));
    match channels {
        Ok((output, errors)) => Ok(Started {
            life,
            input: process.input,
            output,
            errors,
        }),
        Err(error) => {
            life.end(Duration::ZERO).map_err(io::Error::other)?;
            Err(error)
        }
    }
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
        .spawn(move || followed.follow(false))?;
    Ok(life)
}

/// Returns something that starts a program as the app does it.
///
/// A unit test has no program file of the app, and only macOS asks for one.
#[cfg(all(test, unix))]
pub(crate) fn app_for_tests() -> io::Result<tempfile::TempPath> {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(b"#!/bin/sh\ncd \"$2\" || exit; shift 2; exec 3>&-; exec \"$@\"\n")?;
    let path = file.into_temp_path();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
    Ok(path)
}
