// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{env, fmt, io};

use wrensmith_build::computer::Places;
use wrensmith_process::{Environment, Setup};
use wrensmith_project::Folders;
use wrensmith_project::trust::OwnFolders;

use crate::moments::Writing;
use crate::updates::NewUpdater;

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
    /// What looks for new versions of the app. Nothing means that nobody does.
    pub updater: Option<NewUpdater>,
    /// How the person writes a day. Nothing means that the app asks the system.
    pub writing: Option<Writing>,
    /// The disk with the projects.
    pub disk: Disk,
    /// Where a file goes that a person deletes.
    pub trash: Trash,
}

/// Takes a file away. The usual one is the trash of the system, and a check of the app can give another one.
#[derive(Clone)]
pub struct Trash(Arc<Takes>);

type Takes = dyn Fn(&Path) -> io::Result<()> + Send + Sync;

impl Trash {
    /// Makes a trash that does this, on a thread that may wait.
    pub fn that(takes: impl Fn(&Path) -> io::Result<()> + Send + Sync + 'static) -> Self {
        Self(Arc::new(takes))
    }

    pub(crate) fn take(&self, file: &Path) -> io::Result<()> {
        (self.0)(file)
    }
}

impl Default for Trash {
    fn default() -> Self {
        Self::that(wrensmith_desktop::move_to_trash)
    }
}

impl fmt::Debug for Trash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Trash").finish_non_exhaustive()
    }
}

/// What a look at the folder of a project meets.
///
/// The usual one is the real disk. A check of the app can make one that takes long.
#[derive(Clone, Default)]
pub struct Disk(Option<Arc<dyn Fn() + Send + Sync>>);

impl Disk {
    /// Makes a disk that does this before each answer, on the thread that asks.
    pub fn that_first(does: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Some(Arc::new(does)))
    }

    /// Call this right before a look.
    pub(crate) fn begins(&self) {
        if let Some(does) = &self.0 {
            does();
        }
    }
}

impl fmt::Debug for Disk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let which = if self.0.is_some() {
            "of a check"
        } else {
            "real"
        };
        write!(f, "Disk({which})")
    }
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
            user_behind_sudo: user(env::var("SUDO_UID").ok()),
            updater: NewUpdater::of_wrensmith(folders),
            writing: None,
            disk: Disk::default(),
            trash: Trash::default(),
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

/// Reads the number of a user. Anything else counts as nobody.
fn user(number: Option<String>) -> Option<u32> {
    number?.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use wrensmith_build::computer::Places;
    use wrensmith_process::{Environment, Setup};
    use wrensmith_project::{Build, Folders};

    use super::{Disk, Outside, Trash, user};

    /// Git works for the user behind an administrator too, so the look at a repository has to know
    /// who that is.
    #[test]
    fn the_user_behind_an_administrator_is_known() {
        assert_eq!(user(Some("501".to_owned())), Some(501));
        for nobody in [None, Some(String::new()), Some("ann".to_owned())] {
            assert_eq!(user(nobody), None);
        }
        let around = tempfile::tempdir().unwrap();
        let folders = Folders::inside(around.path(), Build::Release);
        let own = |user_behind_sudo| {
            let outside = Outside {
                setup: Setup::new(Environment::default(), PathBuf::new(), PathBuf::new()),
                places: Places::usual(PathBuf::new()),
                cargo_home: None,
                user_behind_sudo,
                updater: None,
                writing: None,
                disk: Disk::default(),
                trash: Trash::default(),
            };
            format!("{:?}", outside.own_folders(&folders))
        };
        assert_ne!(own(None), own(Some(501)));
        assert!(own(Some(501)).contains("501"));
    }
}
