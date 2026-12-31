// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};

use gpui_updater_core::install::{self, StagedInstall};
use gpui_updater_core::{InstallOptions, MsiUi};
use semver::Version;

use crate::{Next, Problem, Setup};

/// An installer that `msiexec` starts when the app has ended.
#[derive(Debug)]
pub(crate) struct Prepared(StagedInstall);

/// The installer asks for the rights that it needs itself.
#[expect(clippy::unnecessary_wraps, reason = "the other systems can say no")]
pub(crate) fn check(_app: &Path) -> Result<(), Problem> {
    Ok(())
}

/// Windows brings an installation back that ended in the middle.
pub(crate) fn clean(_app: &Path) {}

impl Prepared {
    pub(crate) fn new(
        package: &Path,
        app: &Path,
        _version: &Version,
        _setup: &Setup,
    ) -> Result<Self, Problem> {
        let options = InstallOptions::new().msi_ui(MsiUi::Passive);
        Ok(Self(install::stage(package, app, &options)?))
    }

    /// Returns what to start after this program has ended.
    pub(crate) fn put_in_place(self, next: Next) -> Result<Option<PathBuf>, Problem> {
        match next {
            Next::End => {
                self.0.finish_on_quit()?;
                Ok(None)
            }
            // The script installs the package and starts the new app.
            Next::StartAgain => Ok(self.0.finish()?.restart_path),
        }
    }
}
