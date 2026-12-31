// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::Path;
use std::{env, io};

use super::{CODESIGN, REQUIREMENT, quoted, team_in};
use crate::{Problem, TEAM};

/// Returns whether macOS says yes to what we ask, and all that it says.
#[expect(
    clippy::disallowed_types,
    reason = "the test asks the tool itself, and is not the app"
)]
fn vouched(team: &str, app: &Path) -> io::Result<bool> {
    let done = std::process::Command::new(CODESIGN)
        .args(["--verify", "--test-requirement"])
        .arg(format!("{REQUIREMENT}\"{team}\""))
        .arg(app)
        .output()?;
    // 3 is a good seal that does not meet what was asked. Anything else is a mistake in the question.
    match done.status.code() {
        Some(0) => Ok(true),
        Some(3) => Ok(false),
        _ => Err(io::Error::other(
            String::from_utf8_lossy(&done.stderr).into_owned(),
        )),
    }
}

#[expect(
    clippy::disallowed_types,
    reason = "the test asks the tool itself, and is not the app"
)]
fn team_of(app: &Path) -> io::Result<Option<String>> {
    let done = std::process::Command::new(CODESIGN)
        .arg("-dv")
        .arg(app)
        .output()?;
    team_in(&String::from_utf8_lossy(&done.stderr)).map_err(io::Error::other)
}

/// Takes an app of another maker that Apple looked at. The Macs of GitHub have both of these, and there it
/// fails without one: <https://github.com/actions/runner-images/tree/main/images/macos>.
#[expect(
    clippy::panic_in_result_fn,
    reason = "a test uses `?` for its setup and an assertion for its answer"
)]
#[test]
fn apple_vouches_for_the_right_team_alone() -> io::Result<()> {
    // A program of macOS itself has a certificate of Apple, and no team.
    assert!(!vouched(TEAM, Path::new("/usr/bin/true"))?);
    let real = [
        "/Applications/Google Chrome.app",
        "/Applications/Firefox.app",
    ]
    .map(Path::new)
    .into_iter()
    .find(|app| app.is_dir());
    let Some(real) = real else {
        assert!(
            env::var_os("GITHUB_ACTIONS").is_none(),
            "no notarized app is here to try"
        );
        return Ok(());
    };
    let theirs = team_of(real)?.ok_or_else(|| io::Error::other("no team"))?;
    assert!(vouched(&theirs, real)?);
    assert!(!vouched(TEAM, real)?);
    Ok(())
}

/// Every app with a certificate that we can try has a ticket too, so only the words show that we ask for it.
#[test]
fn the_ticket_of_the_notary_is_asked_for() {
    assert!(REQUIREMENT.starts_with("=notarized and anchor apple generic and "));
}

#[test]
fn a_team_is_letters_and_numbers() {
    assert!(quoted(TEAM).is_ok());
    for wrong in ["", "A\" or true", "not set", "A]"] {
        assert!(
            matches!(quoted(wrong), Err(Problem::NotTrusted(_))),
            "{wrong}"
        );
    }
}

#[test]
fn the_name_of_a_folder_is_no_team() {
    let said =
        |team| format!("Executable=/odd\nTeamIdentifier=not set/a.app\nTeamIdentifier={team}\n");
    assert!(matches!(team_in(&said("AB12CD34EF")), Ok(Some(team)) if team == "AB12CD34EF"));
    assert!(matches!(team_in(&said("not set")), Ok(None)));
    assert!(team_in("nothing").is_err());
}
