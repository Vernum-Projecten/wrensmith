// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
use std::io;
#[cfg(unix)]
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use super::start::start;
use super::{App, Channel, Input, Life, Output, PipeWriter};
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

/// Is what has to happen when the system knows the process of a program.
///
/// On macOS and Linux the program itself does not run yet, and it starts only after this went well.
pub(crate) type Known<'a> = &'a dyn Fn(&Arc<Life>) -> io::Result<()>;

/// Says whether somebody still wants the program. It is called many times while a start takes long.
pub(crate) type GoesOn<'a> = &'a dyn Fn() -> bool;

type OnChange = Box<dyn Fn() + Send + Sync>;

/// The error of a start that nobody wants any more.
pub(super) fn stopped() -> io::Error {
    io::Error::other("the start was stopped")
}

/// The system refused the program itself. Every other error of a start is about what stands around it.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub(crate) struct Refused(pub(crate) io::Error);

/// Starts a program that can be ended with everything that it starts.
///
/// `app` is the program file of the app, which macOS and Linux need for a start: see
/// [`guard::stand_when_asked`](crate::guard::stand_when_asked).
///
/// `on_change` runs in another thread each time the program gets further. When `known` fails, the
/// program is ended, and this returns that error.
///
/// On macOS and Linux, a start that `goes_on` stops before the program got its order never runs it. On Windows
/// the system starts the program at once, so this only helps before that.
pub(crate) fn spawn(
    blueprint: &Blueprint,
    app: &App,
    on_change: OnChange,
    known: Known<'_>,
    goes_on: GoesOn<'_>,
) -> io::Result<Started> {
    #[cfg(unix)]
    return spawn_with(blueprint, app, None, on_change, known, goes_on);
    #[cfg(windows)]
    spawn_with(blueprint, app, on_change, known, goes_on)
}

/// Does the same for a program whose input and output is a terminal.
#[cfg(unix)]
pub(crate) fn spawn_in_terminal(
    blueprint: &Blueprint,
    app: &App,
    terminal: &OwnedFd,
    on_change: OnChange,
    known: Known<'_>,
) -> io::Result<Started> {
    spawn_with(blueprint, app, Some(terminal), on_change, known, &|| true)
}

fn spawn_with(
    blueprint: &Blueprint,
    app: &App,
    #[cfg(unix)] terminal: Option<&OwnedFd>,
    on_change: OnChange,
    known: Known<'_>,
    goes_on: GoesOn<'_>,
) -> io::Result<Started> {
    if !blueprint.program.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a program needs a full path",
        ));
    }
    if !goes_on() {
        return Err(stopped());
    }
    // The thread comes first. Without it nobody would wait for the program.
    let (to_thread, from_here) = mpsc::sync_channel::<Arc<Life>>(1);
    thread::Builder::new()
        .name("program".into())
        .spawn(move || {
            if let Ok(life) = from_here.recv() {
                life.follow();
            }
        })?;

    #[cfg(windows)]
    let taskkill = crate::environment::folder_of_windows(&blueprint.environment)
        .join(r"System32\taskkill.exe");
    #[cfg(windows)]
    let (output, errors, process) = (blueprint.output, blueprint.errors, start(blueprint, app)?);
    #[cfg(unix)]
    let (output, errors) = match terminal {
        Some(_) => (Output::Ignore, Output::Ignore),
        None => (blueprint.output, blueprint.errors),
    };
    #[cfg(unix)]
    let process = start(blueprint, app, terminal)?;

    #[cfg(unix)]
    let life = {
        let mark = crate::ending::one(process.id).map(|row| row.mark);
        let kin = crate::ending::Kin::new(process.id, true, mark);
        Arc::new(Life::new(process.id, kin, terminal.is_some(), on_change))
    };
    #[cfg(windows)]
    let life = {
        let group = crate::ending::Group {
            job: process.job,
            program: process.started,
            taskkill,
        };
        Arc::new(Life::new(process.id, group, on_change))
    };

    if to_thread.send(Arc::clone(&life)).is_err() {
        life.end(Duration::ZERO).map_err(io::Error::other)?;
        return Err(io::Error::other("the thread for the program is gone"));
    }
    let begun = known(&life);
    #[cfg(unix)]
    let begun = begun.and_then(|()| process.waiting.hand_over(&life, app, goes_on));
    if let Err(error) = begun {
        life.end(Duration::ZERO).map_err(io::Error::other)?;
        return Err(error);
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

/// Stands in for the app in a unit test, because every start goes through the app.
#[cfg(all(test, unix))]
pub(crate) mod testing {
    use std::io::{self, Write as _};
    use std::os::unix::fs::PermissionsExt as _;

    /// Returns a script that starts this test program as the app.
    pub(crate) fn app() -> io::Result<tempfile::TempPath> {
        let mut file = tempfile::NamedTempFile::new()?;
        let me = std::env::current_exe()?;
        let test = "launch::spawn::testing::stands_in_for_the_app";
        writeln!(
            file,
            "#!/bin/sh\nexec '{}' --exact {test} --ignored --nocapture -- \"$@\"",
            me.display()
        )?;
        let path = file.into_temp_path();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
        Ok(path)
    }

    #[test]
    #[ignore = "other tests start it"]
    fn stands_in_for_the_app() {
        let arguments = std::env::args_os().skip_while(|argument| argument != "--");
        assert!(crate::guard::stand_when_asked(arguments));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Instant;

    use super::*;

    const ENDS: &str = "launch::spawn::tests::ends_before_the_order";

    /// The variable with the script that stands in for the app. A program that ends at once cannot remove its own.
    const SCRIPT: &str = "WRENSMITH_TEST_SCRIPT";

    fn sleeps() -> Blueprint {
        Blueprint {
            program: "/bin/sleep".into(),
            arguments: vec!["1000".into()],
            environment: Environment::default(),
            folder: "/".into(),
            input: Input::Nothing,
            output: Output::Ignore,
            errors: Output::Ignore,
        }
    }

    /// The app is gone at the one moment in which nobody else knows the new process.
    #[expect(
        clippy::disallowed_types,
        reason = "a test starts itself a second time"
    )]
    #[test]
    fn an_app_that_ends_between_the_start_and_the_order_leaves_nothing() {
        let script = testing::app().expect("a script");
        let output = std::process::Command::new(std::env::current_exe().expect("this program"))
            .args(["--exact", ENDS, "--ignored", "--nocapture"])
            .env(SCRIPT, &script)
            .output()
            .expect("an app");
        let said = String::from_utf8_lossy(&output.stdout);
        let id = said
            .lines()
            .find_map(|line| line.split_once("process ")?.1.trim().parse().ok());
        let id: u32 = id.expect("the number of the process");
        let begun = Instant::now();
        while crate::ending::one(id).is_some() {
            if begun.elapsed() > Duration::from_secs(30) {
                let left = i32::try_from(id)
                    .ok()
                    .and_then(rustix::process::Pid::from_raw);
                let end = rustix::process::Signal::KILL;
                rustix::process::kill_process(left.expect("a number"), end).expect("an end");
                panic!("the process is still there");
            }
            thread::yield_now();
        }
    }

    #[expect(clippy::exit, reason = "this is the app that ends at once")]
    #[test]
    #[ignore = "the other test starts it"]
    fn ends_before_the_order() {
        let file = std::env::var_os(SCRIPT).expect("a script");
        let ends = |life: &Arc<Life>| {
            println!("process {}", life.id());
            std::process::exit(0);
        };
        drop(spawn(
            &sleeps(),
            &App::at(file.as_ref()),
            Box::new(|| {}),
            &ends,
            &|| true,
        ));
        panic!("the app went on");
    }

    #[test]
    fn a_program_that_nobody_can_write_down_never_runs() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = testing::app().expect("a script");
        let mark = folder.path().join("it ran");
        let blueprint = Blueprint {
            program: "/usr/bin/touch".into(),
            arguments: vec![mark.clone().into()],
            ..sleeps()
        };
        let life = std::sync::Mutex::new(None);
        let refuses = |known: &Arc<Life>| {
            *life.lock().expect("no panic") = Some(Arc::clone(known));
            // A program that runs too early is done long before this ends.
            assert_eq!(known.wait(Duration::from_secs(1)), None);
            Err(io::Error::other("no"))
        };
        let started = spawn(
            &blueprint,
            &App::at(&file),
            Box::new(|| {}),
            &refuses,
            &|| true,
        );
        assert_eq!(started.expect_err("a refusal").to_string(), "no");
        let life = life.into_inner().expect("no panic").expect("a process");
        assert!(matches!(life.stage(), crate::launch::Stage::Gone(_)));
        assert!(!mark.exists());
    }
}
