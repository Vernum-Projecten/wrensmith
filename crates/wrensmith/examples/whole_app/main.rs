// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Runs the whole app as processes of their own, with a temporary home folder: a start, a
//! second start, an orderly end, a start at the same place, a crash and the start after it.
//!
//! CI runs this on Windows, macOS and Linux, because only a real process shows how each
//! system ends an app and where it puts a window.
#![expect(
    clippy::disallowed_types,
    reason = "this check starts the app as the system does"
)]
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
const HEARS: &str = "the app hears signals";
#[cfg(unix)]
const HANGUP: &str = "the signal SIGHUP";
/// A name that the logs may not hold.
const PROJECT: &str = "my-secret-game";

fn main() -> ExitCode {
    // The app starts other programs through its own file, and here that is this one.
    if wrensmith_process::guard::stand_when_asked(std::env::args_os()) {
        return ExitCode::SUCCESS;
    }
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

    #[cfg(unix)]
    ignores_what_it_was_told_to_ignore(&home)?;

    App::start(&home, "the start before the crash")?.crash()?;
    demand(home.unfinished_runs() == 1, "a crash left no trace")?;
    let mut last = App::start(&home, "the start after the crash")?;
    home.until_logged("earlier runs ended badly", 1)?;
    last.end()?;
    demand(
        home.logged(PROJECT) == 0,
        "the logs hold the name of a project",
    )?;
    opens_soon_enough(&home)
}

/// Holds the app to the 3 seconds of Q-4. Only the release build is as fast as the app of a
/// person. The computers at night are shared, so one start can wait for somebody else, and the
/// one in the middle counts.
fn opens_soon_enough(home: &Home) -> Checked {
    const MOST: u64 = 3_000;
    let mut starts = home.numbers(&format!("{OPEN} milliseconds="));
    starts.sort_unstable();
    let middle = starts
        .get(starts.len() >> 1)
        .ok_or("no log says how long a start took")?;
    eprintln!("the starts took {starts:?} ms");
    demand(
        cfg!(debug_assertions) || *middle <= MOST,
        "the first window took longer than 3 seconds",
    )
}

/// `nohup` starts a program that goes on when the terminal closes.
#[cfg(unix)]
fn ignores_what_it_was_told_to_ignore(home: &Home) -> Checked {
    let app = home.app();
    let mut shell = Command::new("/bin/sh");
    shell
        .args(["-c", "trap '' HUP; exec \"$0\""])
        .arg(app.get_program());
    for (name, value) in app.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    let mut app = App::start_with(shell, home, "the start that ignores a signal")?;
    app.signal("HUP")?;
    app.end()?;
    demand(
        home.logged(HANGUP) == 0,
        "the app ended by a signal that it was told to ignore",
    )?;
    // Without `nohup` it is an orderly end.
    let mut app = App::start(home, "the start that hears a signal")?;
    app.signal("HUP")?;
    let ended = wait(&mut app.0, "the end by a signal")?;
    demand(ended, "the app ended with an error after a signal")?;
    demand(home.logged(HANGUP) == 1, "no log names the signal")
}

fn demand(is_so: bool, otherwise: &'static str) -> Checked {
    if is_so { Ok(()) } else { Err(otherwise.into()) }
}

/// The app in a process, which ends with this value.
struct App(Child);

impl App {
    /// Starts it and waits for its window.
    fn start(home: &Home, name: &str) -> Result<Self, Box<dyn Error>> {
        Self::start_with(home.app(), home, name)
    }

    fn start_with(mut app: Command, home: &Home, name: &str) -> Result<Self, Box<dyn Error>> {
        // A signal before the app hears it would end the process as a crash.
        let signs: &[&str] = if cfg!(unix) { &[OPEN, HEARS] } else { &[OPEN] };
        let before: Vec<_> = signs.iter().map(|sign| home.logged(sign)).collect();
        let app = Self(app.spawn()?);
        for (sign, before) in signs.iter().zip(before) {
            home.until_logged(sign, before + 1)
                .map_err(|error| format!("{name}: {error}"))?;
        }
        Ok(app)
    }

    /// Sends a signal, such as `TERM`.
    #[cfg(unix)]
    fn signal(&self, name: &str) -> Checked {
        let id = self.0.id().to_string();
        let sent = Command::new("kill")
            .args([&format!("-{name}"), &id])
            .status()?;
        demand(sent.success(), "the app could not be asked to end")
    }

    /// Asks for an orderly end, as the system does.
    fn end(&mut self) -> Checked {
        #[cfg(unix)]
        self.signal("TERM")?;
        #[cfg(windows)]
        {
            // As the close button does. `taskkill` can also reach the hidden window through
            // which GPUI gets its own messages, and without that one the app never ends.
            // NOTE: Microsoft, `Process.CloseMainWindow` of .NET.
            let id = self.0.id();
            let close = format!("exit [int](-not (Get-Process -Id {id}).CloseMainWindow())");
            let mut shell = Command::new("powershell");
            let asked = shell.args(["-NoProfile", "-Command", &close]).status()?;
            demand(asked.success(), "the app could not be asked to end")?;
        }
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
