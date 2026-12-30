// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a program gets as its environment.

use wrensmith_process::{FindError, Program, Programs, Source, Word};

use crate::support::{Answer, App, HELPER, all_said};

#[test]
fn a_program_gets_the_environment_with_the_changes() -> Answer {
    let mut app = App::new()?;
    app.set("KEPT", "of the user");
    app.set("TAKEN", "away");
    let programs = app.open()?;
    let start = app
        .start(HELPER)?
        .argument(Word::fixed("environment"))
        .set("ADDED", Word::joined("port=", &Word::number(8080)))
        .unset("TAKEN");
    let text = all_said(&programs.start(start)?);
    let variables: Vec<&str> = text.split_terminator('\0').collect();
    assert!(variables.contains(&"KEPT=of the user"));
    assert!(variables.contains(&"ADDED=port=8080"));
    assert!(!text.contains("TAKEN"));
    Ok(())
}

#[test]
fn a_setup_that_asks_nobody_gives_only_its_own_variables() -> Answer {
    let mut app = App::new()?;
    // Every system has this one in its own `PATH`.
    let tool = if cfg!(windows) { "cmd" } else { "sh" };
    app.set("PATH", app.path("empty"));
    let mut setup = app.setup();
    setup.asks_the_system = false;
    let programs = Programs::open(setup)?;
    for _ in 0..2 {
        let origin = programs.wait_for_environment();
        assert_eq!(origin.source, Source::TheApp);
        assert!(origin.problem.is_none());
        let found = programs.find(&Program::named(tool), None);
        assert_eq!(found, Err(FindError::NotInPath(tool.into())));
        programs.refresh()?;
    }
    Ok(())
}

/// The libraries inside an `AppImage` would break the tools of the user.
#[cfg(unix)]
#[test]
fn nothing_of_an_appimage_reaches_a_program() -> Answer {
    let mut app = App::new()?;
    let image = "/tmp/.mount_WrensmAbCdEf";
    app.set("APPDIR", image);
    app.set("APPIMAGE", "/opt/Wrensmith.AppImage");
    app.set("ARGV0", "./Wrensmith.AppImage");
    app.set("OWD", "/opt");
    app.set("LD_LIBRARY_PATH", format!("{image}/usr/lib/:/opt/lib"));
    app.set("PATH", format!("{image}/usr/bin/:/usr/bin:/bin"));
    app.set("GSETTINGS_SCHEMA_DIR", format!("{image}/usr/share/:"));
    let programs = app.open()?;
    let start = app.start(HELPER)?.argument(Word::fixed("environment"));
    let text = all_said(&programs.start(start)?);
    let variables: Vec<&str> = text.split_terminator('\0').collect();
    assert!(!text.contains(image), "{text}");
    for name in ["APPDIR=", "APPIMAGE=", "ARGV0=", "OWD=", "GSETTINGS_"] {
        assert!(
            !variables.iter().any(|line| line.starts_with(name)),
            "{name}"
        );
    }
    assert!(variables.contains(&"LD_LIBRARY_PATH=/opt/lib"));
    assert!(variables.contains(&"PATH=/from/the/shell:/usr/bin:/bin"));
    Ok(())
}
