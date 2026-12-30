// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app that is killed leaves nothing behind.

#[cfg(unix)]
use std::io::Write as _;
use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{Child, ChildStdout, Stdio};

use crate::support::{Answer, App, HELPER, is_freed, is_held};

/// Is the second app, which also ends when a test fails.
struct OtherApp(Child, BufReader<ChildStdout>);

impl OtherApp {
    fn next_line(&mut self) -> std::io::Result<String> {
        let mut line = String::new();
        self.1.read_line(&mut line)?;
        Ok(line.trim().to_owned())
    }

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
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let out = child.stdout.take().ok_or("no output")?;
    let mut other = OtherApp(child, BufReader::new(out));
    let protection = other.next_line()?;
    Ok((other, protection))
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
    app.guard("no-guard", "exit 1")?;
    let (mut other, protection) = other_app(&app, "no-guard", None)?;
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
    // This guard only passes on what it hears, and ends nothing. It keeps its own output open.
    let guard = app.guard("guard", "cat > \"$0.lists\"")?;
    let lists = crate::support::named_pipe(&app, &app.open()?, "guard.lists")?;
    let (tell, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || -> std::io::Result<()> {
        for list in BufReader::new(std::fs::File::open(lists)?).lines() {
            tell.send(list?).map_err(std::io::Error::other)?;
        }
        Ok(())
    });
    let guard = guard.to_string_lossy();
    let (mut other, _) = other_app(&app, &guard, Some(&script))?;
    let wanted = format!("\"id\":{},", std::fs::read_to_string(&last)?);
    while !heard.recv_timeout(LONG)?.contains(&wanted) {}
    // The guard and the disk get the same lists, and a start waits until the disk has it.
    writeln!(other.0.stdin.as_mut().ok_or("no input")?)?;
    assert_eq!(other.next_line()?, "written");
    other.kill()?;
    // The program that the last start was for can still be there on a busy computer.
    let left = app.open()?.take_leftovers().programs;
    let mut relays = left.into_iter().filter(|program| program.name() == "relay");
    let program = relays.next().ok_or("the program is not found")?;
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
    signal("-TERM", &guard)?;
    signal("-TERM", &other.0.id().to_string())?;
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
pub(crate) fn signal(name: &str, id: &str) -> Answer {
    let status = std::process::Command::new("/bin/kill")
        .args([name, id])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err("no such process".into())
    }
}
