// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An app that is killed leaves nothing behind.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Stdio};

use crate::support::{Answer, App, HELPER, is_freed, is_held};

/// Starts a second app, waits until its programs run, and says what protects them.
#[expect(
    clippy::disallowed_types,
    reason = "this process has to outlive its programs"
)]
fn other_app(app: &App, guard: &str) -> Result<(Child, String), Box<dyn std::error::Error>> {
    let mut child = std::process::Command::new(HELPER)
        .arg("app")
        .arg(app.path(""))
        .arg(guard)
        .env_clear()
        .envs(app.variables.iter().cloned())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut line = String::new();
    let out = child.stdout.take().ok_or("no output")?;
    BufReader::new(out).read_line(&mut line)?;
    Ok((child, line.trim().to_owned()))
}

#[test]
fn programs_end_when_the_app_is_killed() -> Answer {
    let app = App::new()?;
    let (mut child, protection) = other_app(&app, "with-guard")?;
    let expected = if cfg!(windows) { "System" } else { "Guard" };
    assert_eq!(protection, expected);
    assert!(is_held(&app.path("program"))? && is_held(&app.path("child"))?);
    child.kill()?;
    child.wait()?;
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
    let (mut child, protection) = other_app(&app, "without-guard")?;
    assert_eq!(protection, "NextStart");

    // While that app runs, its programs are its own business.
    assert!(app.open()?.take_leftovers().programs.is_empty());

    child.kill()?;
    child.wait()?;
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
