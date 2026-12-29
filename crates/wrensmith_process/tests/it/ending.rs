// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Programs end with their children, and nothing else does.

use std::time::Duration;

use wrensmith_process::{Ended, StartError, Word};

use crate::support::{Answer, App, HELPER, LONG, is_freed, is_held};

#[test]
fn a_program_ends_with_its_child() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let mut running = app.family(&programs, "family")?;
    assert!(is_held(&app.path("mine"))? && is_held(&app.path("child"))?);
    running.end(LONG)?;
    assert!(!is_held(&app.path("mine"))? && !is_held(&app.path("child"))?);
    Ok(())
}

#[test]
fn a_child_in_a_group_of_its_own_ends_too() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    app.family(&programs, "family-apart")?.end(Duration::ZERO)?;
    assert!(!is_held(&app.path("mine"))? && !is_held(&app.path("child"))?);
    Ok(())
}

#[test]
fn a_child_that_outlives_its_program_ends_with_the_app() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let child = app.path("child");
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("orphan"))
        .argument(Word::path(&child)?);
    let running = programs.start(start)?;
    assert_eq!(running.wait(LONG), Some(Ended::Code(0)));
    assert!(is_held(&child)?);
    programs.end_all(Duration::ZERO)?;
    assert!(!is_held(&child)?);
    Ok(())
}

#[test]
fn a_program_that_is_dropped_ends() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    drop(app.family(&programs, "family")?);
    assert!(is_freed(&app.path("mine"))? && is_freed(&app.path("child"))?);
    Ok(())
}

#[test]
fn closing_the_app_ends_every_program_and_no_other() -> Answer {
    let app = App::new()?;
    let stranger = App::new()?;
    let other = stranger.open()?;
    let _stranger = stranger.family(&other, "family")?;
    let programs = app.open()?;
    let running = app.family(&programs, "family")?;
    programs.end_all(LONG)?;
    assert!(running.ended().is_some());
    assert!(!is_held(&app.path("mine"))? && !is_held(&app.path("child"))?);
    assert!(is_held(&stranger.path("mine"))? && is_held(&stranger.path("child"))?);
    Ok(())
}

#[test]
fn nothing_starts_while_the_app_closes() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    assert!(
        programs
            .find(&wrensmith_process::Program::named("x"), None)
            .is_err()
    );
    programs.end_all(Duration::ZERO)?;
    let start = app.start(HELPER)?.argument(Word::fixed("flood"));
    assert!(matches!(programs.start(start), Err(StartError::Closing)));
    Ok(())
}

/// A program can save its work when it is asked, and one that refuses ends as well.
#[cfg(unix)]
#[test]
fn a_program_is_asked_first_and_forced_after_the_limit() -> Answer {
    use crate::support::said;

    let app = App::new()?;
    let programs = app.open()?;
    let polite = app.program(
        "polite",
        "trap 'echo saved; exit 3' TERM; echo ready\nwhile :; do sleep 0.01; done",
    )?;
    let mut running = programs.start(app.start(polite)?)?;
    assert_eq!(said(running.output()), "ready\n");
    assert_eq!(running.end(LONG)?, Ended::Code(3));
    assert_eq!(said(running.output()), "saved\n");

    let stubborn = app.program(
        "stubborn",
        "trap '' TERM; echo ready\nwhile :; do sleep 0.01; done",
    )?;
    let mut running = programs.start(app.start(stubborn)?)?;
    assert_eq!(said(running.output()), "ready\n");
    assert_eq!(running.end(Duration::from_millis(100))?, Ended::Signal(9));
    Ok(())
}

#[test]
fn the_way_a_program_ended_is_known() -> Answer {
    let app = App::new()?;
    let programs = app.open()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("code"))
        .argument(Word::number(42));
    let running = programs.start(start)?;
    assert_eq!(running.wait(LONG), Some(Ended::Code(42)));
    Ok(())
}
