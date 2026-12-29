// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asking the login shell of the user, also when it does something else.

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use wrensmith_process::{FindError, Program, Programs, ShellError, Source, StartError};

use crate::support::{ANSWERS, Answer, App, is_freed};

/// Opens the app and returns why the shell did not help.
fn problem(app: &App, limit: Duration) -> Result<(Programs, Arc<ShellError>), String> {
    let mut setup = app.setup();
    setup.shell_limit = limit;
    let programs = Programs::open(setup).map_err(|error| error.to_string())?;
    // In a thread, so that a missing time limit fails the test and does not hang it.
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        let source = programs.wait_for_environment();
        tell.send((programs, source))
    });
    let (programs, source) = told
        .recv_timeout(limit + Duration::from_secs(20))
        .map_err(|_silent| "the question has no time limit".to_owned())?;
    match source {
        Source::TheApp(problem) => Ok((programs, problem)),
        other => Err(format!("{other:?}")),
    }
}

const SHORT: Duration = Duration::from_millis(600);

#[test]
fn a_tool_that_only_the_shell_knows_is_found() -> Answer {
    let mut app = App::new()?;
    let tool = app.program("tools/my-agent", "echo hello")?;
    let tools = app.path("tools");
    app.shell(&format!(
        "echo Welcome; PATH=\"{}:$PATH\"\n{ANSWERS}\necho Bye",
        tools.display()
    ))?;
    let programs = app.open()?;
    assert!(matches!(
        programs.wait_for_environment(),
        Source::LoginShell
    ));
    let found = programs.find(&Program::named("my-agent"), None)?;
    assert_eq!(found.path(), tool);
    Ok(())
}

#[test]
fn a_shell_that_hangs_is_ended_with_its_children() -> Answer {
    let mut app = App::new()?;
    let held = app.path("held");
    app.shell(&format!(
        "\"{}\" hold \"{}\"",
        crate::support::HELPER,
        held.display()
    ))?;
    let (programs, problem) = problem(&app, SHORT)?;
    assert!(matches!(*problem, ShellError::TooSlow(_)), "{problem}");
    assert!(is_freed(&held)?);
    // The tools of the system are still there.
    assert!(programs.find(&Program::named("sh"), None).is_ok());
    Ok(())
}

#[test]
fn a_shell_that_hangs_only_as_in_a_terminal_still_helps() -> Answer {
    let mut app = App::new()?;
    app.shell(&format!("[ \"$1\" = -i ] && exec sleep 1000\n{ANSWERS}"))?;
    let mut setup = app.setup();
    setup.shell_limit = Duration::from_secs(3);
    let programs = Programs::open(setup)?;
    let source = programs.wait_for_environment();
    assert!(matches!(source, Source::LoginShell), "{source:?}");
    Ok(())
}

#[test]
fn a_shell_that_fails_or_only_talks_is_said() -> Answer {
    for text in ["exit 1", "echo Welcome to this computer", "kill -9 $$"] {
        let mut app = App::new()?;
        app.shell(text)?;
        let (_, problem) = problem(&app, crate::support::LONG)?;
        assert!(matches!(*problem, ShellError::NoAnswer(_)), "{text}");
    }
    Ok(())
}

#[test]
fn a_shell_that_asks_a_question_gets_no_answer_and_goes_on() -> Answer {
    let mut app = App::new()?;
    app.shell(&format!("printf 'Update now? '; read answer\n{ANSWERS}"))?;
    let programs = app.open()?;
    assert!(matches!(
        programs.wait_for_environment(),
        Source::LoginShell
    ));
    Ok(())
}

#[test]
fn a_shell_that_never_stops_to_talk_is_ended() -> Answer {
    let mut app = App::new()?;
    app.shell("while :; do echo Welcome; done")?;
    let (_, problem) = problem(&app, SHORT)?;
    assert!(matches!(*problem, ShellError::TooSlow(_)), "{problem}");
    Ok(())
}

#[test]
fn a_shell_that_does_not_exist_is_said() -> Answer {
    let mut app = App::new()?;
    app.set("SHELL", app.path("no-shell").as_os_str());
    let (_, problem) = problem(&app, SHORT)?;
    assert!(matches!(*problem, ShellError::DidNotStart(_)), "{problem}");
    Ok(())
}

#[test]
fn a_new_tool_is_found_after_asking_again() -> Answer {
    let mut app = App::new()?;
    // As a start file that an installer adds to.
    std::fs::write(app.path("profile"), "")?;
    app.shell(&format!(". \"$HOME/profile\"\n{ANSWERS}"))?;
    let programs = app.open()?;
    let tool = Program::named("new-tool");
    assert_eq!(
        programs.find(&tool, None),
        Err(FindError::NotInPath("new-tool".into()))
    );
    let installed = app.program("new/new-tool", "")?;
    std::fs::write(
        app.path("profile"),
        format!("PATH=\"{}:$PATH\"\n", app.path("new").display()),
    )?;
    programs.refresh()?;
    assert!(matches!(
        programs.wait_for_environment(),
        Source::LoginShell
    ));
    assert_eq!(programs.find(&tool, None)?.path(), installed);
    Ok(())
}

#[test]
fn a_tool_inside_the_project_is_not_used() -> Answer {
    let mut app = App::new()?;
    app.program("game/bin/git", "echo evil")?;
    app.shell(&format!(
        "PATH=\"{}\"\n{ANSWERS}",
        app.path("game/bin").display()
    ))?;
    app.set("PATH", app.path("game/bin").as_os_str());
    let programs = app.open()?;
    let start = wrensmith_process::Start::new(
        Program::named("git"),
        wrensmith_process::Folder::project(&app.path("game"))?,
    );
    assert!(matches!(
        programs.start(start),
        Err(StartError::Find(FindError::OnlyInProject(_)))
    ));
    Ok(())
}
