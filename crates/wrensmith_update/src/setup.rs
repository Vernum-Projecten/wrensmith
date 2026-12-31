// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;
use std::sync::Arc;

use semver::Version;
use wrensmith_process::Programs;
use wrensmith_project::Folders;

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
    /// The app that an update replaces, or nothing to find it from the program that runs.
    pub installed: Option<PathBuf>,
    /// The team at Apple that has to have signed a new version, such as [`TEAM`]. With nothing, it is the
    /// team that signed the installed app, and an app without one takes every app with our signature.
    pub team: Option<String>,
    /// Starts the tools of macOS that check an app.
    pub programs: Arc<Programs>,
}
