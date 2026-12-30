// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::PathBuf;
use std::{env, io};

use wrensmith_build::computer::Places;
use wrensmith_process::{Environment, Setup};
use wrensmith_project::Folders;
use wrensmith_project::trust::OwnFolders;

/// What the app finds outside itself: how it starts programs, and where it looks for tools.
///
/// The app takes [`Outside::usual`]. A check of the app can give it another computer.
#[derive(Clone, Debug)]
pub struct Outside {
    /// How programs start.
    pub setup: Setup,
    /// Where the check of the computer looks.
    pub places: Places,
    /// The value of `CARGO_HOME`.
    pub cargo_home: Option<PathBuf>,
    /// The number of the user behind `sudo`, from `SUDO_UID`.
    pub user_behind_sudo: Option<u32>,
}

impl Outside {
    /// Returns what is outside the app on this computer.
    ///
    /// # Errors
    ///
    /// Returns an error when the system does not say where the program file of the app is.
    pub fn usual(folders: &Folders) -> io::Result<Self> {
        let records = folders.data().join("programs");
        Ok(Self {
            setup: Setup::new(Environment::of_the_app(), env::current_exe()?, records),
            places: Places::usual(folders.data().join("tools")),
            cargo_home: env::var_os("CARGO_HOME").map(PathBuf::from),
            user_behind_sudo: env::var("SUDO_UID").ok().and_then(|user| user.parse().ok()),
        })
    }

    /// Returns the folders of the person, with the usual places for the settings of Git.
    pub(super) fn own_folders(&self, folders: &Folders) -> OwnFolders {
        let own = OwnFolders::of(folders, self.cargo_home.as_deref());
        match self.user_behind_sudo {
            Some(user) => own.started_with_sudo_by(user),
            None => own,
        }
    }
}
