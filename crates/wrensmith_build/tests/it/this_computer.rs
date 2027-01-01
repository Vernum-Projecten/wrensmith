// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The check of the computer that runs the tests, on all three systems (PRJ-3).

use wrensmith_build::computer::{Part, Places, State, check, parts};
use wrensmith_project::System;

use crate::support::{Answer, App};

/// This runs the real tools of the computer that runs the tests, which has them all.
#[test]
fn a_computer_that_builds_this_test_has_what_it_needs() -> Answer {
    let app = App::new()?;
    let places = Places::usual(app.path("home"));
    let programs = app.open()?;
    for part in parts(System::current()) {
        // A computer that runs the tests does not need the libraries of Bevy.
        if *part == Part::LinuxLibraries {
            continue;
        }
        let checked = check(&programs, &places, *part, &|| true).ok_or("nothing")?;
        assert!(
            matches!(checked.state, State::Found(Some(_))),
            "{checked:?}"
        );
        assert_eq!(checked.help, []);
    }
    Ok(())
}
