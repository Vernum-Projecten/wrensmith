// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folder in the cache that holds a package and what belongs to it.
//!
//! It is opened without following a link in its place, and everything is written, renamed and removed in that open
//! folder. A person can put something there too, so only what has a whole name of ours goes away, and the folder
//! itself always stays.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read as _, Write as _};
#[cfg(any(windows, test))]
use std::path::Path;
use std::path::PathBuf;

use wrensmith_place::app::{AppFolder, At};
#[cfg(windows)]
use wrensmith_place::number_of_disk;
use wrensmith_project::{Folders, create_private_folder};

use crate::Problem;
use crate::own;

/// Puts our identifier before a name, so that no person gives the same one to a file of their own. A script has one
/// dot alone, because security software blocks others.
macro_rules! ours {
    ($name:literal) => {
        concat!("eu-wrensmith-update-", $name)
    };
}

/// The name is ours, and never one that a server gives.
pub(crate) const PACKAGE: &str = if cfg!(target_os = "macos") {
    ours!("package.tar.gz")
} else if cfg!(windows) {
    ours!("package.msi")
} else {
    ours!("package.appimage")
};
/// The package before each byte of it is there and right.
pub(crate) const PART: &str = ours!("package.part");
pub(crate) const VERSIONS: &str = ours!("versions.json");
pub(crate) const SIGNATURE: &str = ours!("versions.json.minisig");
#[cfg(windows)]
pub(crate) const UNPACK: &str = ours!("unpack.cmd");
#[cfg(windows)]
pub(crate) const UNPACK_LOG: &str = ours!("unpack.log");
#[cfg(windows)]
pub(crate) const INSTALL: &str = ours!("install.cmd");
#[cfg(windows)]
pub(crate) const INSTALL_LOG: &str = ours!("install.log");

/// How the name of a folder begins in which a new version is tried.
pub(crate) const TRIAL: &str = ours!("trial-");

/// What of ours can be in the folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ours {
    /// The package.
    Package,
    /// The file about versions with its signature, which say that the package is ready.
    Versions,
    /// A file of one try.
    OfOneTry,
    /// A folder in which a version was tried.
    Trial,
}

/// Each file of ours. Only Windows has the scripts and their logs.
const FILES: [(&str, Ours); if cfg!(windows) { 8 } else { 4 }] = [
    (PACKAGE, Ours::Package),
    (VERSIONS, Ours::Versions),
    (SIGNATURE, Ours::Versions),
    (PART, Ours::OfOneTry),
    #[cfg(windows)]
    (UNPACK, Ours::OfOneTry),
    #[cfg(windows)]
    (UNPACK_LOG, Ours::OfOneTry),
    #[cfg(windows)]
    (INSTALL, Ours::OfOneTry),
    #[cfg(windows)]
    (INSTALL_LOG, Ours::OfOneTry),
];

/// The place of the folder, whatever stands there.
#[derive(Clone, Debug)]
pub(crate) struct Downloads(PathBuf);

impl Downloads {
    pub(crate) fn of(folders: &Folders) -> Self {
        Self(folders.cache().join("update"))
    }

    /// Makes the folder, so that only this user can open it, whatever the umask is.
    ///
    /// Others could change one that was open to them, so all of ours goes then, also a link with a name of ours. The
    /// folder is closed first, so that nothing new comes.
    pub(crate) fn make(&self) -> Result<OpenDownloads, Problem> {
        let make = || -> io::Result<OpenDownloads> {
            let folder = match self.enter() {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    create_private_folder(&self.0)?;
                    self.enter()?
                }
                opened => opened?,
            };
            let is_private = folder.is_private()?;
            let open = OpenDownloads {
                folder,
                path: self.0.clone(),
            };
            if !is_private {
                open.folder.make_private()?;
                open.try_to_remove(|_| true)?;
            }
            Ok(open)
        };
        let open = make().map_err(Problem::of_downloads(&self.0))?;
        #[cfg(windows)]
        self.is_protected()?;
        Ok(open)
    }

    /// Refuses a folder outside of the profile of this user, such as one behind a link or on a disk that is connected
    /// in the profile. Only the profile keeps other users out, and the app itself stands in it too.
    ///
    /// The cache is `Wrensmith\cache` there, so the profile is the third folder above this one.
    #[cfg(windows)]
    fn is_protected(&self) -> Result<(), Problem> {
        let real = |path: &std::path::Path| {
            std::fs::canonicalize(path).map_err(Problem::of_downloads(&self.0))
        };
        let folder = real(&self.0)?;
        let profile = self.0.ancestors().nth(3).map(real).transpose()?;
        let is_inside = profile.is_some_and(|profile| {
            // The path of a disk without a letter stays inside.
            let disk = number_of_disk(&profile);
            folder.starts_with(&profile) && disk.is_some() && disk == number_of_disk(&folder)
        });
        if is_inside {
            Ok(())
        } else {
            Err(Problem::OutsideOfTheProfile(self.0.clone()))
        }
    }

    /// Opens the folder when it is one of this user. In that of another one nothing is ours.
    fn enter(&self) -> io::Result<AppFolder> {
        let folder = AppFolder::open(&self.0)?;
        if folder.is_mine()? {
            Ok(folder)
        } else {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }

    /// Opens the folder that an earlier start made. Nobody trusts what is in one that others can change.
    pub(crate) fn open(&self) -> Result<OpenDownloads, Problem> {
        let open = || -> io::Result<OpenDownloads> {
            let folder = self.enter()?;
            if folder.is_private()? {
                Ok(OpenDownloads {
                    folder,
                    path: self.0.clone(),
                })
            } else {
                Err(io::ErrorKind::PermissionDenied.into())
            }
        };
        let open = open().map_err(Problem::of_downloads(&self.0))?;
        #[cfg(windows)]
        self.is_protected()?;
        Ok(open)
    }

    /// Removes these of our files and folders. Nobody waits for that, so an error only goes to the log.
    pub(crate) fn remove(&self, which: impl Fn(Ours) -> bool) {
        let path = self.0.clone();
        let removed = self
            .enter()
            .and_then(|folder| OpenDownloads { folder, path }.try_to_remove(which));
        match removed {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                tracing::warn!(folder = %self.0.display(), %error, "an old download stays");
            }
            _ => {}
        }
    }
}

/// The folder while it is open.
#[derive(Debug)]
pub(crate) struct OpenDownloads {
    folder: AppFolder,
    path: PathBuf,
}

impl OpenDownloads {
    /// Returns the path, for the programs of Windows. Nobody can move the folder there while this is open.
    #[cfg(windows)]
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Opens one of our files to read it.
    pub(crate) fn read(&self, name: &str) -> Result<File, Problem> {
        self.folder.read(name).map_err(Problem::of_the_system)
    }

    /// Reads one of our files that is not larger than this.
    pub(crate) fn read_all(&self, name: &str, most: u64) -> io::Result<Vec<u8>> {
        let file = self.folder.read(name)?;
        if file.metadata()?.len() > most {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let mut bytes = Vec::new();
        file.take(most).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Makes one of our files anew.
    pub(crate) fn new_file(&self, name: &str) -> Result<File, Problem> {
        let made = self.folder.new_file(name);
        made.map_err(Problem::of_downloads(&self.path))
    }

    /// Writes one of our files anew.
    pub(crate) fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> Result<(), Problem> {
        let mut file = self.new_file(name)?;
        file.write_all(bytes.as_ref())
            .map_err(Problem::of_the_system)
    }

    /// Gives the package its real name.
    pub(crate) fn part_is_whole(&self) -> Result<(), Problem> {
        let renamed = self.folder.rename(PART, PACKAGE);
        renamed.map_err(Problem::of_downloads(&self.path))
    }

    /// Removes these of our files and folders.
    pub(crate) fn remove(&self, which: impl Fn(Ours) -> bool) {
        if let Err(error) = self.try_to_remove(which) {
            tracing::warn!(folder = %self.path.display(), %error, "an old download stays");
        }
    }

    /// Asks the disk for each name, so that it says itself whether a name in other letters is the same.
    fn try_to_remove(&self, which: impl Fn(Ours) -> bool) -> io::Result<()> {
        let mut first = Ok(());
        for (name, _) in FILES.into_iter().filter(|(_, ours)| which(*ours)) {
            let name = OsStr::new(name);
            let removed = match self.folder.at(name) {
                // We make no folder with that name.
                Ok(At::Folder) => Ok(()),
                Ok(At::File | At::Link) => self.folder.remove(name),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            };
            first = first.and(removed);
        }
        if which(Ours::Trial) {
            for name in self.folder.names()? {
                if own::is_name(&name, OsStr::new(TRIAL))
                    && self.folder.at(&name).is_ok_and(|at| at != At::File)
                {
                    first = first.and(self.folder.remove(&name));
                }
            }
        }
        first
    }
}

#[cfg(test)]
mod tests;
