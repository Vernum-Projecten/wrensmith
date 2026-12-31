// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folder in the cache that holds a package and what belongs to it.
//!
//! It is opened without following a link in its place, and what goes away in it goes away in that open folder.
//! Only what has a name of ours is removed, because a person can put something there too.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use wrensmith_project::{Folders, OpenFolder, create_private_folder};

use crate::Problem;
use crate::place::PACKAGE;
use crate::versions::Signed;

/// How the names of our folders for the moment begin.
const FOR_THE_MOMENT: &str = "Wrensmith-";

/// So many letters and numbers come behind it, by chance.
const LETTERS: usize = 6;

/// Makes a folder for the moment. When the app is stopped before it removes that, a later start does it.
pub(crate) fn for_the_moment(around: &Path) -> io::Result<tempfile::TempDir> {
    tempfile::Builder::new()
        .prefix(FOR_THE_MOMENT)
        .rand_bytes(LETTERS)
        .tempdir_in(around)
}

/// The files that belong to one try. Only Windows has the scripts and their logs.
const OF_ONE_TRY: [&str; 5] = [
    "Wrensmith.part",
    "unpack.cmd",
    "unpack.log",
    "install.cmd",
    "install.log",
];

/// Makes a new file that only this user can open, whatever the umask is, in the place of an old one. Somebody else
/// can still have that open, and a link would lead elsewhere.
pub(crate) fn new_file(path: &Path) -> io::Result<File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Writes a whole file with [`new_file`].
pub(crate) fn write(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    new_file(path)?.write_all(bytes.as_ref())
}

/// What of ours can be in the folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ours {
    /// The package.
    Package,
    /// The file about versions with its signature, which say that the package is ready.
    Versions,
    /// A file of one try.
    OfOneTry,
    /// A folder for the moment, such as one in which a version was tried.
    ForTheMoment,
}

impl Ours {
    fn of(name: &OsStr, is_folder: bool) -> Option<Self> {
        let name = name.to_str()?;
        if is_folder {
            let letters = name.strip_prefix(FOR_THE_MOMENT)?;
            let is_ours = letters.len() == LETTERS
                && letters.bytes().all(|letter| letter.is_ascii_alphanumeric());
            return is_ours.then_some(Self::ForTheMoment);
        }
        if name == package_name() {
            Some(Self::Package)
        } else if Signed::NAMES.contains(&name) {
            Some(Self::Versions)
        } else if OF_ONE_TRY.contains(&name) {
            Some(Self::OfOneTry)
        } else {
            None
        }
    }
}

/// The name is ours, and never one that a server gives.
fn package_name() -> String {
    format!("Wrensmith.{PACKAGE}")
}

#[derive(Clone, Debug)]
pub(crate) struct Downloads(PathBuf);

impl Downloads {
    pub(crate) fn of(folders: &Folders) -> Self {
        Self(folders.cache().join("update"))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn package(&self) -> PathBuf {
        self.0.join(package_name())
    }

    /// Makes the folder, so that only this user can open it, whatever the umask is.
    ///
    /// Of one that others could change, our files go first, because somebody can still have one of them open.
    pub(crate) fn make_private(&self) -> Result<(), Problem> {
        let make = || -> io::Result<()> {
            let folder = match OpenFolder::of_the_app(&self.0) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    create_private_folder(&self.0)?;
                    OpenFolder::of_the_app(&self.0)?
                }
                opened => opened?,
            };
            if !folder.is_private()? {
                remove(&folder, |_| true)?;
                folder.make_private()?;
            }
            Ok(())
        };
        make().map_err(Problem::of_downloads(&self.0))
    }

    /// Returns what an earlier start kept, when nobody else could change it.
    pub(crate) fn kept(&self) -> Option<Signed> {
        let folder = self.open()?;
        if folder.is_private().unwrap_or(false) {
            Signed::kept(&self.0).ok()
        } else {
            None
        }
    }

    /// Removes these of our files and folders. Nobody waits for that, so an error only goes to the log.
    pub(crate) fn remove(&self, which: impl Fn(Ours) -> bool) {
        let _was_there: bool = self.try_to_remove(which);
    }

    /// Removes everything of ours, and the folder too when nothing else is in it.
    pub(crate) fn remove_all(&self) {
        // Windows would remove a link in its place.
        if self.try_to_remove(|_| true) {
            let _stays = fs::remove_dir(&self.0);
        }
    }

    /// Returns whether the folder is there and a real one.
    fn try_to_remove(&self, which: impl Fn(Ours) -> bool) -> bool {
        let Some(folder) = self.open() else {
            return false;
        };
        if let Err(error) = remove(&folder, which) {
            tracing::debug!(%error, "an old download stays");
        }
        true
    }

    fn open(&self) -> Option<OpenFolder> {
        match OpenFolder::of_the_app(&self.0) {
            Ok(folder) => Some(folder),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    tracing::warn!(folder = %self.0.display(), %error, "the folder for downloads stays as it is");
                }
                None
            }
        }
    }
}

fn remove(folder: &OpenFolder, which: impl Fn(Ours) -> bool) -> io::Result<()> {
    let mut first = Ok(());
    for name in folder.names()? {
        let path = Path::new(&name);
        let Ok(found) = folder.symlink_metadata(path) else {
            continue;
        };
        // A link has no name of ours, whatever it is called.
        if found.is_symlink() || !Ours::of(&name, found.is_dir()).is_some_and(&which) {
            continue;
        }
        let removed = if found.is_dir() {
            folder.remove_folder(path)
        } else {
            folder.remove_file(path)
        };
        first = first.and(removed);
    }
    first
}

#[cfg(test)]
mod tests;
