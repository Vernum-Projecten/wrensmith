// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Runs the whole app as processes of their own, with a temporary home folder: a start, a
//! second start, an orderly end, a start at the same place, a crash and the start after it.
//!
//! CI runs this on Windows, macOS and Linux, because only a real process shows how each
//! system ends an app and where it puts a window.

#![expect(clippy::print_stderr, reason = "a failed check says what went wrong")]

mod home;
mod place;

use std::error::Error;
use std::process::{Child, Command, ExitCode};
use std::thread;
use std::time::{Duration, Instant};

use home::Home;

type Checked = Result<(), Box<dyn Error>>;

/// Tells a process of this program to be the app.
const APP: &str = "WRENSMITH_CHECK_IS_THE_APP";
const LIMIT: Duration = Duration::from_secs(60);
const STEP: Duration = Duration::from_millis(50);

const OPEN: &str = "the first window is open";
/// A name that the logs may not hold.
const PROJECT: &str = "my-secret-game";

fn main() -> ExitCode {
    if let Ok(part) = std::env::var(APP) {
        match part.as_str() {
            place::RESIZE => place::open(true),
            place::REOPEN => place::open(false),
            _ => wrensmith::run(),
        }
        return ExitCode::SUCCESS;
    }
    match check() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn check() -> Checked {
    let home = Home::new()?;

    let mut first = App::start(&home, "the first start")?;
    let mut second = home.app().arg(PROJECT).spawn()?;
    let ended = wait(&mut second, "the second start")?;
    demand(ended, "the second start did not hand over")?;
    home.until_logged("a later start handed over", 1)?;
    first.end()?;
    demand(
        home.unfinished_runs() == 0,
        "an orderly end looks like a crash",
    )?;

    place::check(&home)?;

    App::start(&home, "the start before the crash")?.crash()?;
    demand(home.unfinished_runs() == 1, "a crash left no trace")?;
    let mut last = App::start(&home, "the start after the crash")?;
    home.until_logged("earlier runs ended badly", 1)?;
    last.end()?;
    demand(
        home.logged(PROJECT) == 0,
        "the logs hold the name of a project",
    )
}

fn demand(is_so: bool, otherwise: &'static str) -> Checked {
    if is_so { Ok(()) } else { Err(otherwise.into()) }
}

/// The app in a process, which ends with this value.
struct App(Child);

impl App {
    /// Starts it and waits for its window.
    fn start(home: &Home, name: &str) -> Result<Self, Box<dyn Error>> {
        let before = home.logged(OPEN);
        let app = Self(home.app().spawn()?);
        home.until_logged(OPEN, before + 1)
            .map_err(|error| format!("{name}: {error}"))?;
        // Some systems place the window a moment after it opened.
        thread::sleep(Duration::from_secs(1));
        Ok(app)
    }

    /// Asks for an orderly end, as the system does.
    fn end(&mut self) -> Checked {
        let id = self.0.id().to_string();
        let mut ask = if cfg!(windows) {
            let mut ask = Command::new("taskkill");
            ask.args(["/PID", &id]);
            ask
        } else {
            let mut ask = Command::new("kill");
            ask.args(["-TERM", &id]);
            ask
        };
        demand(ask.status()?.success(), "the app could not be asked to end")?;
        let ended = wait(&mut self.0, "the end")?;
        demand(ended, "the app ended with an error")
    }

    fn crash(mut self) -> Checked {
        self.0.kill()?;
        self.0.wait()?;
        Ok(())
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // It ended already when the checks went well.
        match self.0.kill() {
            Ok(()) | Err(_) => {}
        }
    }
}

/// Waits for the end of a process, and says whether it went well.
fn wait(process: &mut Child, name: &str) -> Result<bool, Box<dyn Error>> {
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        if let Some(status) = process.try_wait()? {
            return Ok(status.success());
        }
        thread::sleep(STEP);
    }
    process.kill()?;
    Err(format!("{name} takes longer than {LIMIT:?}").into())
}
