// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_project::Build;

/// Which program this is and where it runs, for the top of each log and report.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct About {
    /// The version of the app.
    pub version: String,
    /// Whether people installed it or a developer built it.
    pub build: Build,
    /// The system with its version and processor, such as `macOS 27.2, aarch64`.
    pub system: String,
}

impl About {
    /// Returns the version and build in a few words.
    pub(crate) fn program(&self) -> String {
        let build = match self.build {
            Build::Release => "release",
            Build::Development => "development",
        };
        format!("Wrensmith {} ({build})", self.version)
    }
}
