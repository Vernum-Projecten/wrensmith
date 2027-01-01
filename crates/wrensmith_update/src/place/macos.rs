// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::env;
use std::path::{Path, PathBuf};

use super::{Found, bundle};
use crate::{Problem, Setup, TEAM};

pub(super) fn find(setup: &Setup) -> Result<Found, Problem> {
    let program = env::current_exe().map_err(Problem::of_the_system)?;
    let Some(app) = around(&program) else {
        return Ok(Found::Other);
    };
    Ok(if setup.is_of_our_team(app)? {
        Found::Ours(PathBuf::from(app))
    } else {
        Found::Other
    })
}

impl Setup {
    /// Says whether our team signed an app. Only such an app replaces itself. One that somebody built has no team, or
    /// another one.
    ///
    /// It is public so that a test release asks the same about its own signed app.
    ///
    /// # Errors
    ///
    /// When nobody knows who signed it, as for an app without any signature.
    pub fn is_of_our_team(&self, app: &Path) -> Result<bool, Problem> {
        let team = bundle::team(&self.programs, app)?;
        let ours = self.wanted_team().unwrap_or(TEAM);
        Ok(is_ours(team.as_deref(), ours))
    }
}

fn is_ours(team: Option<&str>, ours: &str) -> bool {
    team == Some(ours)
}

/// Returns the app that a program is the main part of.
fn around(program: &Path) -> Option<&Path> {
    let programs = program.parent()?;
    let app = programs.parent()?.parent()?;
    (programs.ends_with("Contents/MacOS") && app.extension()? == "app").then_some(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_team_makes_our_app() {
        assert!(is_ours(Some(TEAM), TEAM));
        assert!(!is_ours(Some("AB12CD34EF"), TEAM));
        assert!(!is_ours(None, TEAM));
    }

    #[test]
    fn an_app_stands_around_its_program() {
        let app = Path::new("/a/Wrensmith.app");
        assert_eq!(around(&app.join("Contents/MacOS/wrensmith")), Some(app));
        for wrong in [
            "/a/Wrensmith.app/wrensmith",
            "/a/b/Contents/MacOS/wrensmith",
            "/wrensmith",
        ] {
            assert_eq!(around(Path::new(wrong)), None, "{wrong}");
        }
    }
}
