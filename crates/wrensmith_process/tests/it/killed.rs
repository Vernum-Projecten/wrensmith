// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app that is killed leaves nothing behind.

use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{Child, Stdio};

use crate::support::{Answer, App, HELPER, is_freed, is_held};

/// Is the second app, which also ends when a test fails.
struct OtherApp(Child);

impl OtherApp {
    fn kill(&mut self) -> std::io::Result<()> {
        self.0.kill()?;
        self.0.wait().map(drop)
    }
}

impl Drop for OtherApp {
    fn drop(&mut self) {
        // It is gone already when the test went well.
        drop(self.kill());
    }
}

/// Starts a second app, waits until its programs run, and says what protects them.
#[expect(
    clippy::disallowed_types,
    reason = "this process has to outlive its programs"
)]
fn other_app(
    app: &App,
    guard: &str,
    program: Option<&Path>,
) -> Result<(OtherApp, String), Box<dyn std::error::Error>> {
    let mut child = std::process::Command::new(HELPER)
        .arg("app")
        .arg(app.path(""))
        .arg(guard)
        .args(program)
        .env_clear()
        .envs(app.variables.iter().cloned())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut line = String::new();
    let out = child.stdout.take().ok_or("no output")?;
    BufReader::new(out).read_line(&mut line)?;
    Ok((OtherApp(child), line.trim().to_owned()))
}

#[test]
fn programs_end_when_the_app_is_killed() -> Answer {
    let app = App::new()?;
    let (mut other, protection) = other_app(&app, "with-guard", None)?;
    let expected = if cfg!(windows) { "System" } else { "Guard" };
    assert_eq!(protection, expected);
    assert!(is_held(&app.path("program"))? && is_held(&app.path("child"))?);
    other.kill()?;
    assert!(is_freed(&app.path("program"))? && is_freed(&app.path("child"))?);
    let left = app.open()?.take_leftovers();
    assert!(left.programs.is_empty() && left.unreadable.is_empty());
    Ok(())
}

/// Without its guard the app cannot help it, so the next start finds the programs.
#[cfg(unix)]
#[test]
fn the_next_start_finds_what_a_killed_app_left() -> Answer {
    use crate::support::LONG;

    let app = App::new()?;
    let (mut other, protection) = other_app(&app, "without-guard", None)?;
    assert_eq!(protection, "NextStart");

    // While that app runs, its programs are its own business.
    assert!(app.open()?.take_leftovers().programs.is_empty());

    other.kill()?;
    let mut programs = app.open()?;
    let mut left = programs.take_leftovers().programs;
    assert_eq!(left.len(), 1);
    // Finding it did not end it.
    assert!(is_held(&app.path("program"))? && is_held(&app.path("child"))?);
    let program = left.pop().ok_or("one program")?;
    assert!(HELPER.ends_with(program.name()));
    program.end(LONG)?;
    assert!(!is_held(&app.path("program"))? && !is_held(&app.path("child"))?);
    drop(programs);
    assert!(app.open()?.take_leftovers().programs.is_empty());
    Ok(())
}

/// The list on the disk follows the processes, also when the program itself is long gone.
#[cfg(unix)]
#[test]
fn the_next_start_finds_a_process_that_came_later() -> Answer {
    use crate::support::LONG;

    let app = App::new()?;
    let last = app.path("last");
    let script = app.program("relay", &crate::support::relay(&last))?;
    let (mut other, _) = other_app(&app, "without-guard", Some(&script))?;
    let id = std::fs::read_to_string(&last)?;
    let written = || -> std::io::Result<bool> {
        for entry in std::fs::read_dir(app.path("records"))? {
            let path = entry?.path();
            if path.extension().is_some_and(|ending| ending == "json") {
                let text = std::fs::read_to_string(path)?;
                return Ok(text.contains(&format!("\"id\":{id},")));
            }
        }
        Ok(false)
    };
    let begun = std::time::Instant::now();
    while !written()? {
        assert!(begun.elapsed() < LONG, "the list on the disk stays old");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    other.kill()?;
    let mut left = app.open()?.take_leftovers().programs;
    let program = left.pop().ok_or("one program")?;
    assert_eq!(program.name(), "relay");
    assert!(is_held(&last)?);
    program.end(LONG)?;
    assert!(!is_held(&last)?);
    Ok(())
}

/// `killall wrensmith` ends the app and its guard, which have the same name.
#[cfg(unix)]
#[test]
fn programs_end_when_the_app_and_its_guard_are_asked_to_end() -> Answer {
    let app = App::new()?;
    let (mut other, _) = other_app(&app, "with-guard", None)?;
    let guard = guard_of(&other)?;
    ask_to_end(&guard)?;
    ask_to_end(&other.0.id().to_string())?;
    other.0.wait()?;
    assert!(is_freed(&app.path("program"))? && is_freed(&app.path("child"))?);
    Ok(())
}

/// Finds the guard of the second app, which is a child of it.
#[cfg(unix)]
#[expect(
    clippy::disallowed_types,
    reason = "this looks at the second app from outside"
)]
fn guard_of(other: &OtherApp) -> Result<String, Box<dyn std::error::Error>> {
    let table = std::process::Command::new("/bin/ps")
        .args(["-A", "-o", "pid=,ppid=,args="])
        .output()?;
    let app = other.0.id().to_string();
    String::from_utf8_lossy(&table.stdout)
        .lines()
        .filter(|line| line.contains("--wrensmith-guards-programs"))
        .map(|line| line.split_ascii_whitespace())
        .find_map(|mut fields| {
            let id = fields.next()?;
            (fields.next()? == app).then(|| id.to_owned())
        })
        .ok_or_else(|| "the app has no guard".into())
}

#[cfg(unix)]
#[expect(
    clippy::disallowed_types,
    reason = "this plays a person who ends the app"
)]
fn ask_to_end(id: &str) -> Answer {
    let status = std::process::Command::new("/bin/kill")
        .args(["-TERM", id])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err("no such process".into())
    }
}
