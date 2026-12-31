// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Lets a new version start once before it takes the place of the old one.
//!
//! The old app starts the new one with one word, and with a folder for the files of that moment. The new one
//! starts its engine, says that it is ready, and ends. The words and the answer never change, because every old
//! version uses them.

use std::ffi::{OsStr, OsString};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use semver::Version;
use wrensmith_process::{Ended, Environment, Folder, Output, Program, Programs, Start, Word};

use crate::Problem;
use crate::downloads::TRIAL;
use crate::own::OwnFolder;
use crate::problem::Cause;

/// What the app is asked.
const WORD: &str = "--self-check";

const ENGINE: &str = "wrensmith_engine";

/// The engine gets less time than the app, so that the app can still say what went wrong.
const ENGINE_LIMIT: Duration = Duration::from_secs(40);

/// The time that a program gets to end after its limit.
const ENDING: Duration = Duration::from_secs(1);

/// More than either program says.
const MOST: usize = 16 * 1024;

fn answer(version: &str) -> String {
    format!("wrensmith {version} is ready")
}

/// Answers when an older version asks whether this one works here, and says how the program ends then.
///
/// Call it in the first lines of `main`, before a window or a log is opened. It starts the engine beside the
/// app, opens no window and no project, and writes only in the folder that the older version names.
#[must_use]
pub fn answer_when_asked(
    arguments: impl IntoIterator<Item = OsString>,
    version: &str,
) -> Option<ExitCode> {
    let mut arguments = arguments.into_iter().skip(1);
    if arguments.next()? != WORD {
        return None;
    }
    // A person who tries it by hand names none.
    let around = arguments
        .next()
        .map_or_else(std::env::temp_dir, PathBuf::from);
    let said = match engine_starts(version, &around) {
        Ok(()) => writeln!(io::stdout(), "{}", answer(version)),
        Err(problem) => {
            let _said = writeln!(io::stderr(), "{problem}");
            return Some(ExitCode::FAILURE);
        }
    };
    Some(if said.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn engine_starts(version: &str, around: &Path) -> Result<(), Cause> {
    let records = OwnFolder::new(around, OsStr::new(TRIAL))?;
    let environment: Environment = std::env::vars_os().collect();
    let mut setup = wrensmith_process::Setup::new(
        environment,
        std::env::current_exe()?,
        records.path().to_owned(),
    );
    setup.asks_the_system = false;
    let programs = Programs::open(setup)?;
    let start = Start::new(
        Program::beside_the_app(ENGINE),
        Folder::elsewhere(records.path())?,
    )
    .argument(Word::fixed("--version"));
    let said = run(&programs, start, ENGINE_LIMIT)?;
    if said.trim() == format!("{ENGINE} {version}") {
        Ok(())
    } else {
        Err(format!("the engine says {:?}, and not {version}", said.trim()).into())
    }
}

/// Says why a program did not do what it was asked.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Trouble {
    #[error("it could not start")]
    NotStarted(#[source] Cause),
    #[error("it did not end within {} seconds", .0.as_secs())]
    NotInTime(Duration),
    #[error("it ended with {how}: {errors}")]
    Ended { how: Ended, errors: String },
}

/// Starts the new app and waits for its answer.
pub(crate) fn starts(
    app: &Path,
    around: &Path,
    version: &Version,
    limit: Duration,
    programs: &Programs,
) -> Result<(), Problem> {
    // A new app that is stopped leaves its files, and they go away with this folder. When this app is stopped
    // too, its next start removes what lies in `around`.
    let temporary = OwnFolder::new(around, OsStr::new(TRIAL)).map_err(Problem::of_the_system)?;
    let ask = || -> Result<String, Cause> {
        let folder = app.parent().ok_or("no folder")?;
        // `TMPDIR` stays as it is, because an AppImage mounts itself there. Ubuntu 26.04 allows that below the
        // home folder and `/tmp`, and not beside an app in `/opt`:
        // <https://gitlab.com/apparmor/apparmor/-/blob/master/profiles/apparmor.d/fusermount3>
        let start = Start::new(Program::of_the_system(app)?, Folder::elsewhere(folder)?)
            .argument(Word::fixed(WORD))
            .argument(Word::path(temporary.path())?);
        Ok(run(programs, start, limit)?)
    };
    let said = ask().map_err(Problem::DoesNotStart)?;
    // A library can write lines of its own.
    if said
        .lines()
        .any(|line| line.trim() == answer(&version.to_string()))
    {
        Ok(())
    } else {
        Err(Problem::DoesNotStart(
            format!("it says {:?}, and not that {version} is ready", said.trim()).into(),
        ))
    }
}

/// Returns what a program says when it ends well and in time.
pub(crate) fn run(programs: &Programs, start: Start, limit: Duration) -> Result<String, Trouble> {
    let start = start
        .output(Output::Keep { bytes: MOST })
        .errors(Output::Keep { bytes: MOST });
    let mut running = programs
        .start(start)
        .map_err(|error| Trouble::NotStarted(error.into()))?;
    let Some(ended) = running.wait(limit) else {
        if let Err(error) = running.end(ENDING) {
            tracing::warn!(%error, "a program that took too long still runs");
        }
        return Err(Trouble::NotInTime(limit));
    };
    let text = |kept: Option<&wrensmith_process::Kept>| {
        kept.map_or_default(|kept| {
            let _whole: bool = kept.wait_for_the_end(ENDING);
            kept.take().text
        })
    };
    if ended.went_well() {
        return Ok(text(running.output()));
    }
    Err(Trouble::Ended {
        how: ended,
        errors: text(running.errors()).trim().to_owned(),
    })
}
