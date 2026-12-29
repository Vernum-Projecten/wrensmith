// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Asking the login shell of the user, also when it does something else.

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use wrensmith_process::{
    EnvironmentProblem, FindError, Origin, Program, Programs, ShellError, Source, StartError,
};

use crate::support::{ANSWERS, Answer, App, HELPER, LONG, is_freed};

/// Opens the app and returns it with the first answer.
fn answered(app: &App, limit: Duration) -> Result<(Programs, Origin), String> {
    let mut setup = app.setup();
    setup.shell_limit = limit;
    let programs = Programs::open(setup).map_err(|error| error.to_string())?;
    // In a thread, so that a missing time limit fails the test and does not hang it.
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        let origin = programs.wait_for_environment();
        tell.send((programs, origin))
    });
    told.recv_timeout(limit + LONG)
        .map_err(|_silent| "the question has no time limit".to_owned())
}

/// Opens the app and returns why the shell did not help.
fn problem(app: &App, limit: Duration) -> Result<(Programs, Arc<ShellError>), String> {
    match answered(app, limit)? {
        (
            programs,
            Origin {
                source: Source::TheApp,
                problem: Some(EnvironmentProblem::NoAnswer(cause)),
                ..
            },
        ) => Ok((programs, cause)),
        (_, other) => Err(format!("{other:?}")),
    }
}

/// Time limits to try one after another. A busy computer can need the longer ones before the
/// shell of a test gets as far as the test needs.
const LIMITS: [Duration; 4] = [
    Duration::from_millis(600),
    Duration::from_secs(3),
    Duration::from_secs(12),
    Duration::from_secs(48),
];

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
    let origin = programs.wait_for_environment();
    assert_eq!(origin.source, Source::LoginShell);
    assert!(origin.problem.is_none());
    let found = programs.find(&Program::named("my-agent"), None)?;
    assert_eq!(found.path(), tool);
    Ok(())
}

#[test]
fn a_shell_that_hangs_is_ended_with_its_children() -> Answer {
    for limit in LIMITS {
        let mut app = App::new()?;
        let held = app.path("held");
        app.shell(&format!("\"{HELPER}\" hold \"{}\"", held.display()))?;
        let (programs, problem) = problem(&app, limit)?;
        assert!(matches!(*problem, ShellError::TooSlow(_)), "{problem}");
        // The tools of the system are still there.
        assert!(programs.find(&Program::named("sh"), None).is_ok());
        // The file is the sign that the child was there at all.
        if held.exists() {
            assert!(is_freed(&held)?);
            return Ok(());
        }
    }
    Err("the shell never started its child".into())
}

/// A slow start file of the terminal hides what it adds, so the app has to say it.
#[test]
fn a_shell_that_hangs_only_as_in_a_terminal_still_helps_and_that_is_said() -> Answer {
    let mut last = None;
    for limit in LIMITS {
        let mut app = App::new()?;
        app.shell(&format!("[ \"$1\" = -i ] && exec sleep 1000\n{ANSWERS}"))?;
        let (programs, origin) = answered(&app, limit)?;
        // The second try gets a third of the time, which can be too short.
        if origin.source == Source::LoginShellWithoutTerminal {
            assert!(matches!(
                origin.problem,
                Some(EnvironmentProblem::StartFilesLeftOut(cause))
                    if matches!(*cause, ShellError::TooSlow(_))
            ));
            assert_eq!(
                programs.environment().map(|origin| origin.source),
                Some(Source::LoginShellWithoutTerminal)
            );
            return Ok(());
        }
        last = Some(origin);
    }
    Err(format!("{last:?}").into())
}

/// A tool that was found before the user looked again has to be found after it.
#[test]
fn a_question_that_fails_later_keeps_the_good_answer() -> Answer {
    let mut app = App::new()?;
    let tool = app.program("tools/my-agent", "")?;
    app.shell(&format!(
        "[ -e \"$HOME/broken\" ] && exit 1\nPATH=\"{}:$PATH\"\n{ANSWERS}",
        app.path("tools").display()
    ))?;
    let programs = app.open()?;
    assert_eq!(programs.wait_for_environment().source, Source::LoginShell);
    std::fs::write(app.path("broken"), "")?;
    programs.refresh()?;
    let origin = programs.wait_for_environment();
    assert_eq!(origin.source, Source::LoginShell);
    assert!(matches!(
        origin.problem,
        Some(EnvironmentProblem::StillTheEarlierAnswer(cause))
            if matches!(*cause, ShellError::NoAnswer(_))
    ));
    let found = programs.find(&Program::named("my-agent"), None)?;
    assert_eq!(found.path(), tool);

    std::fs::remove_file(app.path("broken"))?;
    programs.refresh()?;
    assert!(programs.wait_for_environment().problem.is_none());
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
    let origin = programs.wait_for_environment();
    assert_eq!(origin.source, Source::LoginShell);
    assert!(origin.problem.is_none());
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
    let origin = programs.wait_for_environment();
    assert_eq!(origin.source, Source::LoginShell);
    assert!(origin.problem.is_none());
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
        wrensmith_process::Folder::project(&wrensmith_project::ProjectRoot::open(
            app.path("game"),
        )?),
    );
    assert!(matches!(
        programs.start(start),
        Err(StartError::Find(FindError::OnlyInProject(_)))
    ));
    Ok(())
}
