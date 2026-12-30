// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::CString;
use std::fs::File;
use std::io::{self, PipeReader, Read as _, Write as _};
use std::os::fd::{AsFd, AsRawFd as _, OwnedFd};
use std::os::unix::ffi::OsStrExt as _;
use std::process::ChildStdin;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use nix::spawn::{PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags, posix_spawn};
use nix::sys::signal::{Signal, kill};

use super::order::{READY, UNKNOWN, VERSION, order};
use super::starter::{ANSWER, ORDER};
use super::{Process, boxed};
use crate::guard::BECOMES;
use crate::launch::{App, AppProblem, Blueprint, Input, Output, PipeWriter};

// From `sys/spawn.h` of the macOS SDK. `nix` and `libc` do not name them.
/// The process leads a session of its own.
const SETSID: i32 = 0x0400;
/// The process gets only the files that are given to it.
const CLOEXEC_DEFAULT: i32 = 0x4000;
/// How long the app may take to become the program. It takes about 10 ms.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);

/// Starts a process that leads a session of its own.
///
/// The standard library makes a copy of the app for this, with `fork`. The parts of macOS then
/// run code in the copy, and end it when another thread of the app was busy to set one of them
/// up, such as the watch on files. `posix_spawn` makes no copy. It cannot be told a folder
/// without `unsafe` code of ours, so `app` starts first in the new process, reads its order from
/// a pipe and becomes the program. The number of the process stays the same. Arguments and
/// variables of the program stand in the order, because macOS takes `DYLD_` variables away from
/// a signed app, and other users can read the arguments of a process.
#[expect(
    clippy::disallowed_methods,
    reason = "this is the one place that starts programs"
)]
pub(in crate::launch) fn start(blueprint: &Blueprint, app: &App) -> io::Result<Process> {
    let (input, ours) = match blueprint.input {
        Input::Nothing => (OwnedFd::from(File::open("/dev/null")?), None),
        Input::Open => {
            let (theirs, ours) = io::pipe()?;
            let ours = ChildStdin::from(OwnedFd::from(ours));
            (theirs.into(), Some(PipeWriter(ours)))
        }
    };
    let (their_output, our_output) = output(blueprint.output)?;
    let (their_errors, our_errors) = output(blueprint.errors)?;
    let order = order(std::process::id(), blueprint).written()?;
    let (their_order, mut our_order) = io::pipe()?;
    let (mut our_answer, their_answer) = io::pipe()?;

    // A number that is in the way of another one would be closed too early.
    let files = [
        above(&input)?,
        above(&their_output)?,
        above(&their_errors)?,
        above(&their_order)?,
        above(&their_answer)?,
    ];
    drop((input, their_output, their_errors, their_order, their_answer));
    let mut actions = PosixSpawnFileActions::init()?;
    for (file, number) in files.iter().zip([0, 1, 2, ORDER, ANSWER]) {
        actions.add_dup2(file.as_raw_fd(), number)?;
    }
    let mut attributes = PosixSpawnAttr::init()?;
    attributes.set_flags(PosixSpawnFlags::from_bits_retain(SETSID | CLOEXEC_DEFAULT))?;
    let place = app.place();
    let or_moved = |problem: io::Error| {
        if app.is_at(&place) {
            problem
        } else {
            io::Error::other(AppProblem::Moved)
        }
    };
    let arguments = [place.as_os_str(), BECOMES.as_ref(), VERSION.as_ref()]
        .map(|argument| CString::new(argument.as_bytes()));
    let arguments = arguments.into_iter().collect::<Result<Vec<_>, _>>()?;
    // The new process is the app until it becomes the program, so it loads as the app did.
    let environment = std::env::vars_os()
        .map(|(name, value)| CString::new([name.as_bytes(), b"=", value.as_bytes()].concat()))
        .collect::<Result<Vec<_>, _>>()?;
    let pid = posix_spawn(
        place.as_path(),
        &actions,
        &attributes,
        &arguments,
        &environment,
    )
    .map_err(|error| or_moved(error.into()))?;
    drop(files);

    let (says, hears) = mpsc::channel();
    // The app cannot be kept waiting by a process that hangs, or by another program that holds
    // the pipe. This thread then stays until the pipe closes.
    thread::spawn(move || {
        // One that ended already says so with its answer.
        drop(our_order.write_all(&order));
        drop(our_order);
        let mut answer = Vec::new();
        drop(says.send(our_answer.read_to_end(&mut answer).map(|_| answer)));
    });
    let answer = hears
        .recv_timeout(ANSWERS_WITHIN)
        .unwrap_or_else(|_| Err(io::Error::other(AppProblem::Silent)));
    if !matches!(answer.as_deref(), Ok([READY])) {
        // One that says nothing and stays is no app, and nobody else would end it.
        kill(pid, Signal::SIGKILL)?;
        let ended = crate::launch::collect(pid.as_raw().unsigned_abs());
        return Err(match answer.map_err(or_moved)?.split_first() {
            Some((&READY, error)) => <[u8; 4]>::try_from(error)
                .map_or_else(io::Error::other, |error| {
                    io::Error::from_raw_os_error(i32::from_ne_bytes(error))
                }),
            Some((&UNKNOWN, _)) => io::Error::other(AppProblem::Moved),
            _ => or_moved(io::Error::other(AppProblem::Ended(ended))),
        });
    }
    Ok(Process {
        id: u32::try_from(pid.as_raw()).map_err(io::Error::other)?,
        input: ours,
        output: our_output.map(boxed),
        errors: our_errors.map(boxed),
    })
}

/// Returns where the program writes, and where the app reads that.
fn output(wanted: Output) -> io::Result<(OwnedFd, Option<PipeReader>)> {
    match wanted {
        Output::Ignore => {
            let nowhere = File::options().write(true).open("/dev/null")?;
            Ok((nowhere.into(), None))
        }
        Output::Keep { .. } | Output::Direct => {
            let (ours, theirs) = io::pipe()?;
            Ok((theirs.into(), Some(ours)))
        }
    }
}

/// Returns the same file under a number that no file of the program has.
fn above(file: &impl AsFd) -> io::Result<OwnedFd> {
    Ok(rustix::io::fcntl_dupfd_cloexec(file, ANSWER + 1)?)
}

/// The app watches its settings with `FSEvents`, about when the first programs start.
///
/// macOS sets up `FSEvents` once in a process. A copy that `fork` makes at that moment is ended
/// by the system, so each round here needs a new process.
#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use notify::{RecursiveMode, Watcher as _};

    use super::*;
    use crate::Environment;
    use crate::ending::Ended;
    use crate::launch::{spawn, testing};

    const ROUNDS: usize = 10;
    const AT_ONCE: usize = 4;

    #[expect(
        clippy::disallowed_types,
        reason = "a test starts itself a second time"
    )]
    #[test]
    fn every_program_starts_while_a_watch_on_files_begins() {
        let me = std::env::current_exe().expect("this program");
        let round = || {
            let output = std::process::Command::new(&me)
                .args(["--exact", "launch::start::macos::tests::one_round"])
                .args(["--ignored", "--nocapture"])
                .output()
                .expect("a round");
            let said = String::from_utf8_lossy(&output.stdout);
            let is_well = output.status.success() && said.contains("1 passed");
            if !is_well {
                let errors = String::from_utf8_lossy(&output.stderr);
                eprintln!("{}\n{said}\n{errors}", output.status);
            }
            is_well
        };
        let failed: usize = thread::scope(|scope| {
            let rounds: Vec<_> = (0..AT_ONCE)
                .map(|_| scope.spawn(|| (0..ROUNDS).filter(|_| !round()).count()))
                .collect();
            rounds
                .into_iter()
                .map(|failed| failed.join().unwrap_or(ROUNDS))
                .sum()
        });
        assert_eq!(failed, 0, "of {AT_ONCE} times {ROUNDS} rounds");
    }

    /// Starts eight programs from four threads, just after four others began to watch a folder.
    #[test]
    #[ignore = "the other test starts it"]
    fn one_round() {
        let folder = tempfile::tempdir().expect("a folder");
        let file = testing::app().expect("a script");
        let app = App::at(&file);
        let blueprint = Blueprint {
            program: "/usr/bin/true".into(),
            arguments: Vec::new(),
            environment: Environment::default(),
            folder: "/".into(),
            input: Input::Nothing,
            output: Output::Ignore,
            errors: Output::Ignore,
        };
        let all_well = thread::scope(|scope| {
            for _ in 0..AT_ONCE {
                scope.spawn(|| {
                    let mut watcher = notify::recommended_watcher(|_change| {}).expect("a watcher");
                    watcher
                        .watch(folder.path(), RecursiveMode::Recursive)
                        .expect("a watch");
                });
            }
            let starts: Vec<_> = (0..AT_ONCE)
                .map(|_| {
                    scope.spawn(|| {
                        (0..2).all(|_| {
                            let started =
                                spawn(&blueprint, &app, Box::new(|| {})).expect("a program");
                            let ended = started.life.wait(Duration::from_secs(60));
                            ended == Some(Ended::Code(0))
                        })
                    })
                })
                .collect();
            starts
                .into_iter()
                .all(|starts| starts.join().is_ok_and(|well| well))
        });
        assert!(all_well, "a program did not run");
    }
}
