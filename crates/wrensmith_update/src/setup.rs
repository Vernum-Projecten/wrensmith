// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use semver::Version;
use ureq::http::Uri;
use wrensmith_process::Programs;
use wrensmith_project::Folders;

use crate::{Problem, trial};

/// The team at Apple that signs Wrensmith. It stands in every signed app, and is no secret.
pub const TEAM: &str = "A8S2486A44";

/// Says where new versions are told, and whose word counts.
#[derive(Clone, Debug)]
pub struct Source {
    /// The address of the file about versions. Its signature has `.minisig` behind it.
    pub address: String,
    /// Who may sign the file about versions.
    pub versions: Keys,
    /// Who may sign a package.
    pub packages: Keys,
    /// The id of the app, which the file has to name.
    pub app: String,
    /// The line of releases, which the file has to name too. A line supports one version of Bevy.
    pub line: String,
}

impl Source {
    /// Returns where Wrensmith tells its new versions, for the version that runs.
    ///
    /// Each line of releases has a file of its own, such as `0.x`.
    #[must_use]
    pub fn of_wrensmith(runs: &Version) -> Self {
        let line = format!("{}.x", runs.major);
        Self {
            address: format!("https://wrensmith.eu/updates/{line}.json"),
            versions: Keys::of_versions(),
            packages: Keys::of_packages(),
            app: "eu.wrensmith.Wrensmith".to_owned(),
            line,
        }
    }

    /// Says whether a server on this computer tells the versions, as in a test.
    pub(crate) fn is_here(&self) -> bool {
        self.address
            .parse::<Uri>()
            .ok()
            .and_then(|address| address.host()?.parse::<IpAddr>().ok())
            .is_some_and(|host| host.is_loopback())
    }
}

/// Is a public key of minisign, and a second one while we change from one to the other.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Keys {
    /// The key.
    pub key: String,
    /// The other key that counts as well.
    pub other: Option<String>,
}

impl Keys {
    /// Returns the key that signs the packages of Wrensmith. Each use waits for the owner (ADR 0047).
    #[must_use]
    pub fn of_packages() -> Self {
        Self::only("RWTyEvVt6Jahkm7M9BCzX1Eskfez7+SqJYYR/R8INElaTiX9Ix2KMqg4")
    }

    /// Returns the key that signs the file about the versions of Wrensmith.
    #[must_use]
    pub fn of_versions() -> Self {
        Self::only("RWRygIbp8qCIJp6QCuG/XeL7tluHbXn5w2XxeYJCC24+qSmoyrzc5uxF")
    }

    fn only(key: &str) -> Self {
        Self {
            key: key.to_owned(),
            other: None,
        }
    }

    pub(crate) fn all(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.key).chain(&self.other)
    }
}

/// Says what [`Updates`](crate::Updates) needs to know about the app.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The version that runs.
    pub version: Version,
    /// Where new versions come from.
    pub source: Source,
    /// The folders of the app. A download stands in the cache, and what a person chose in the data.
    pub folders: Folders,
    /// The app that an update replaces, or nothing to find out how the program that runs came here.
    pub installed: Option<PathBuf>,
    /// The team at Apple that has to have signed a new version. With nothing it is [`TEAM`].
    ///
    /// Only for a server on this computer, as in a test, nothing means the team of the installed app, and an app
    /// without one then takes every app with the right signature.
    pub team: Option<String>,
    /// Whether a new version has to start once beside the old one. Take [`TRIAL`].
    pub trial: Trial,
    /// Starts the tools of macOS that check an app.
    pub programs: Arc<Programs>,
}

/// Says whether a new version has to start once before it takes the place of the old one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Trial {
    /// It has to start within this time.
    Within(Duration),
    /// It is not tried, so one that does not start can take the place. Only for a test whose package has no
    /// program in it.
    Skipped,
}

/// The first start can take long, because macOS and scanners for viruses look at every file.
pub const TRIAL: Trial = Trial::Within(Duration::from_mins(2));

impl Setup {
    /// Lets the new version start once. Its files for the moment stand in `around`.
    pub(crate) fn try_out(
        &self,
        program: &Path,
        around: &Path,
        version: &Version,
    ) -> Result<(), Problem> {
        let Trial::Within(limit) = self.trial else {
            tracing::warn!("nobody tries whether the new version starts");
            return Ok(());
        };
        trial::starts(program, around, version, limit, &self.programs)
    }

    /// Returns the team that has to have signed a new version, or nothing to take that of the installed app.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "only macOS has teams")
    )]
    pub(crate) fn wanted_team(&self) -> Option<&str> {
        let ours = (!self.source.is_here()).then_some(TEAM);
        self.team.as_deref().or(ours)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::error::Error;

    use wrensmith_process::{Environment, Programs};
    use wrensmith_project::Build;

    use super::*;

    #[expect(
        clippy::panic_in_result_fn,
        reason = "a test uses `?` for its setup and an assertion for its answer"
    )]
    #[test]
    fn only_a_test_can_leave_our_team_out() -> Result<(), Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        let programs = wrensmith_process::Setup::new(
            Environment::default(),
            folder.path().join("app"),
            folder.path().join("records"),
        );
        let mut setup = Setup {
            version: Version::new(0, 1, 0),
            source: Source {
                address: String::new(),
                versions: Keys::of_versions(),
                packages: Keys::of_packages(),
                app: String::new(),
                line: String::new(),
            },
            folders: Folders::inside(folder.path(), Build::Release),
            installed: None,
            team: None,
            trial: Trial::Skipped,
            programs: Programs::open(programs)?.into(),
        };
        for address in [
            "https://wrensmith.eu/updates/0.x.json",
            "",
            "https://127.0.0.1.eu",
        ] {
            setup.source.address = address.to_owned();
            assert_eq!(setup.wanted_team(), Some(TEAM), "{address}");
        }
        setup.source.address = "http://127.0.0.1:80/versions.json".to_owned();
        assert_eq!(setup.wanted_team(), None);
        setup.team = Some("OTHER".to_owned());
        assert_eq!(setup.wanted_team(), Some("OTHER"));
        Ok(())
    }
}
