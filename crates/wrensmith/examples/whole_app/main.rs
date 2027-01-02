// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Runs the whole app as processes of their own, with a temporary home folder: a start, a
//! second start, an orderly end, a start at the same place, a second start with a project, a
//! crash and the start after it.
//!
//! On the computers of GitHub it also lets the system ask for less motion.
//!
//! On Windows it takes the mouse and the keyboard for a few seconds, to use the menus.
//!
//! CI runs this on Windows, macOS and Linux, because only a real process shows how each
//! system ends an app and where it puts a window.
#![expect(
    clippy::disallowed_types,
    reason = "this check starts the app as the system does"
)]
#![expect(clippy::print_stderr, reason = "a failed check says what went wrong")]

#[cfg(windows)]
mod hands;
mod home;
mod later;
#[cfg(any(target_os = "macos", windows))]
mod motion;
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
            later::TRUST | later::IS_OPENED => {
                if later::play(&part).is_err() {
                    return ExitCode::FAILURE;
                }
            }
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
    home.until_no_start_counts()?;
    let mut second = home.app().arg(PROJECT).spawn()?;
    let ended = wait(&mut second, "the second start")?;
    demand(ended, "the second start did not hand over")?;
    home.until_logged("a later start handed over", 1)?;
    home.until_no_start_counts()?;
    first.end()?;
    demand(
        home.unfinished_runs() == 0,
        "an orderly end looks like a crash",
    )?;

    #[cfg(any(target_os = "macos", windows))]
    motion::check(&home)?;
    place::check(&home)?;
    later::check(&home, PROJECT)?;
    #[cfg(windows)]
    hands::use_the_menus(&home, PROJECT)?;

    #[cfg(windows)]
    windows_can_end_it(&home)?;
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

/// Another program and the end of a session ask in their own ways.
#[cfg(windows)]
fn windows_can_end_it(home: &Home) -> Checked {
    let mut app = App::start(home, "the start before taskkill")?;
    let id = app.0.id().to_string();
    let asked = Command::new("taskkill").args(["/PID", &id]).status()?;
    demand(asked.success(), "taskkill could not ask the app to end")?;
    let ended = wait(&mut app.0, "the end by taskkill")?;
    demand(ended, "the app ended with an error after taskkill")?;

    let mut app = App::start(home, "the start before the end of a session")?;
    let id = app.0.id().to_string();
    let asked = Command::new("powershell")
        .args(["-NoProfile", "-Command", END_OF_A_SESSION])
        .env("WRENSMITH_CHECK_ID", id)
        .status()?;
    demand(
        asked.success(),
        "the app could not hear the end of a session",
    )?;
    let ended = wait(&mut app.0, "the end with a session")?;
    demand(ended, "the app ended with an error at the end of a session")?;
    demand(
        home.unfinished_runs() == 0,
        "an end that Windows asked for looks like a crash",
    )
}

/// Tells every window of a process that the person logs off, as Windows does: first
/// `WM_QUERYENDSESSION` to all, and `WM_ENDSESSION` when each one agreed, both with `ENDSESSION_LOGOFF`.
/// NOTE: Microsoft, `WM_QUERYENDSESSION` and `WM_ENDSESSION`.
#[cfg(windows)]
const END_OF_A_SESSION: &str = r#"
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class Session {
    delegate bool Each(IntPtr window, IntPtr more);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr more);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint id);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(
        IntPtr window, uint message, IntPtr first, IntPtr second, uint flags, uint wait, out IntPtr answer);
    public static void End(uint process) {
        var windows = new List<IntPtr>();
        EnumWindows((window, more) => {
            uint id;
            GetWindowThreadProcessId(window, out id);
            if (id == process) windows.Add(window);
            return true;
        }, IntPtr.Zero);
        if (windows.Count == 0) throw new Exception("the app has no window");
        IntPtr logOff = new IntPtr(unchecked((int)0x80000000));
        IntPtr answer;
        foreach (var window in windows) {
            SendMessageTimeoutW(window, 0x11, IntPtr.Zero, logOff, 2, 5000, out answer);
            if (answer == IntPtr.Zero) throw new Exception("a window did not agree");
        }
        // The process can end at the first of these, and then the others go to nobody.
        foreach (var window in windows)
            SendMessageTimeoutW(window, 0x16, new IntPtr(1), logOff, 2, 5000, out answer);
    }
}
'@
[Session]::End([uint32]$env:WRENSMITH_CHECK_ID)
"#;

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
        demand(self.close_window()?, "the app could not be asked to end")?;
        let ended = wait(&mut self.0, "the end")?;
        demand(ended, "the app ended with an error")
    }

    /// Does what the close button of its window does, and says whether there was a window.
    ///
    /// `WM_CLOSE` to the hidden window through which GPUI gets its own messages would take that window
    /// away, and without it the app never ends.
    /// NOTE: Microsoft, `Process.CloseMainWindow` of .NET.
    #[cfg(windows)]
    fn close_window(&self) -> Result<bool, Box<dyn Error>> {
        let id = self.0.id();
        let close = format!("exit [int](-not (Get-Process -Id {id}).CloseMainWindow())");
        let mut shell = Command::new("powershell");
        let asked = shell.args(["-NoProfile", "-Command", &close]).status()?;
        Ok(asked.success())
    }

    /// Ends an app that has a project. On Windows the start screen comes after the last project, and the
    /// app ends when that closes too.
    fn end_with_project(&mut self) -> Checked {
        #[cfg(windows)]
        {
            let start = Instant::now();
            while self.0.try_wait()?.is_none() && start.elapsed() < LIMIT {
                // Between two windows there can be none.
                self.close_window()?;
                thread::sleep(Duration::from_secs(1));
            }
            let ended = wait(&mut self.0, "the end with a project")?;
            demand(ended, "the app ended with an error")
        }
        #[cfg(not(windows))]
        self.end()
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
            if !status.success() {
                eprintln!("{name}: {status}");
            }
            return Ok(status.success());
        }
        thread::sleep(STEP);
    }
    process.kill()?;
    Err(format!("{name} takes longer than {LIMIT:?}").into())
}
