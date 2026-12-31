// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::{OsStr, OsString};
#[cfg(not(target_os = "macos"))]
use std::fs::File;
#[cfg(not(target_os = "macos"))]
use std::fs::Permissions;
use std::os::unix::ffi::OsStrExt as _;
#[cfg(not(target_os = "macos"))]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::{fs, io};

use rustix::fs::{Access, access};
use semver::Version;
use wrensmith_place::app::{AppFolder, OWNER};
#[cfg(not(target_os = "macos"))]
use wrensmith_project::flush_file;
use wrensmith_project::{Swapped, flush_folder, move_to_free_place, swap};

#[cfg(target_os = "macos")]
use super::bundle;
use crate::downloads::{OpenDownloads, PACKAGE, TRIAL};
use crate::own::{self, OwnFolder};
use crate::seal::Seal;
use crate::{Next, Problem, Setup};

/// The old app has this name in our folder when the disk cannot swap. It waits there until the new one
/// stands at its place.
const ASIDE: &str = "old";

/// The new app has this name in our folder, or lies in a folder with it.
const NEW: &str = "new";

/// A whole new version beside the app. Dropping it removes it.
#[derive(Debug)]
pub(crate) struct Prepared {
    folder: OwnFolder,
    new: PathBuf,
    app: PathBuf,
}

/// Says whether the app can be replaced.
pub(crate) fn check(app: &Path) -> Result<(), Problem> {
    // macOS starts a downloaded app from a copy that nobody can change, until a person moves the app.
    if app
        .components()
        .any(|part| part.as_os_str() == "AppTranslocation")
    {
        return Err(Problem::WrongPlace("macOS runs a copy of the app".into()));
    }
    // To move a folder, a user needs the right to change the folder itself.
    [Some(app), app.parent()]
        .into_iter()
        .flatten()
        .try_for_each(|place| access(place, Access::WRITE_OK))
        .map_err(|error| Problem::of_the_system(error.into()))
}

/// An end in the middle loses no app here, so it can always begin.
#[expect(clippy::unnecessary_wraps, reason = "Windows can say no")]
pub(crate) fn may_begin() -> Result<(), Problem> {
    Ok(())
}

/// Removes what a run left that ended in the middle.
pub(crate) fn clean(app: &Path) {
    if let Err(error) = bring_back(app).and_then(|()| remove_old(app)) {
        tracing::warn!(%error, "an old update beside the app stays");
    }
}

/// Gives the old app its place again when a run ended between the two moves of a disk that cannot swap.
fn bring_back(app: &Path) -> io::Result<()> {
    if app.symlink_metadata().is_ok() {
        return Ok(());
    }
    for (_open, folder) in folders(app)? {
        let aside = folder.join(ASIDE);
        if aside.symlink_metadata().is_ok() {
            tell_about(move_to_free_place(&aside, app)?);
            return Ok(());
        }
    }
    Ok(())
}

impl Prepared {
    pub(crate) fn new(
        downloads: &OpenDownloads,
        seal: &Seal,
        app: &Path,
        version: &Version,
        setup: &Setup,
    ) -> Result<Self, Problem> {
        let package = downloads.read(PACKAGE)?;
        let folder = folder_beside(app).map_err(Problem::of_the_system)?;
        #[cfg(target_os = "macos")]
        let new = {
            let package = seal.check(package)?;
            // After this the seal of the app itself counts, in a folder that nobody else can open.
            let new = bundle::unpack(package, &folder.path().join(NEW))?;
            bundle::check(&new, app, version, setup)?;
            setup.try_out(
                &new.join("Contents/MacOS/wrensmith"),
                folder.path(),
                version,
            )?;
            new
        };
        #[cfg(not(target_os = "macos"))]
        let new = {
            // The signature of the file names its version, and nothing here has a seal.
            let new = folder.path().join(NEW);
            copy(package, &new, app).map_err(Problem::of_the_system)?;
            // The copy, because the folder of the package is another one.
            seal.check(File::open(&new).map_err(Problem::of_the_system)?)?;
            setup.try_out(&new, folder.path(), version)?;
            new
        };
        flush_folder(folder.path());
        Ok(Self {
            folder,
            new,
            app: app.to_owned(),
        })
    }

    /// Lets both change places. Where the disk can do that in one step, there is a whole app at every
    /// moment.
    ///
    /// Returns what to start after this program has ended.
    pub(crate) fn put_in_place(self, next: Next) -> Result<Option<PathBuf>, Problem> {
        let aside = self.folder.path().join(ASIDE);
        let Swapped { old, beside } = swap(&self.new, &self.app, &aside);
        tell_about(beside);
        match old {
            Ok(old) => tracing::debug!(old = %old.display(), "the new version took its place"),
            Err(error) => {
                if aside.symlink_metadata().is_ok() {
                    // It holds the only old app, and the next start brings that back.
                    self.folder.keep();
                }
                return Err(Problem::of_the_system(error));
            }
        }
        if let Some(around) = self.app.parent() {
            flush_folder(around);
        }
        Ok((next == Next::StartAgain).then_some(self.app))
    }
}

/// Another app that somebody saved in the moment of a move stands beside ours, and stays there.
fn tell_about(others: impl IntoIterator<Item = PathBuf>) {
    for other in others {
        tracing::warn!(other = %other.display(), "somebody saved another app in the same moment");
    }
}

/// How the names of our folders beside the app begin. Another user can have one too.
fn beginning(app: &Path) -> io::Result<OsString> {
    let mut begin = OsString::from(".");
    begin.push(app.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    begin.push(format!(".update-{}-", rustix::process::getuid().as_raw()));
    Ok(begin)
}

/// Makes a folder beside the app, on the same disk.
fn folder_beside(app: &Path) -> io::Result<OwnFolder> {
    let around = app.parent().ok_or(io::ErrorKind::InvalidInput)?;
    OwnFolder::new(around, &beginning(app)?)
}

/// Finds our folders beside the app. The name alone says too little, because others can write beside an app that a
/// group may change. So this user has to own the folder, and only what an update makes may be in it.
fn folders(app: &Path) -> io::Result<Vec<(AppFolder, PathBuf)>> {
    let begin = beginning(app)?;
    let mut found = Vec::new();
    for entry in fs::read_dir(app.parent().ok_or(io::ErrorKind::InvalidInput)?)? {
        let entry = entry?;
        if own::is_name(&entry.file_name(), &begin)
            && let Ok(folder) = AppFolder::open(&entry.path())
            && folder.is_mine()?
            && folder.names()?.iter().all(|name| is_of_an_update(name))
        {
            found.push((folder, entry.path()));
        }
    }
    Ok(found)
}

fn is_of_an_update(name: &OsStr) -> bool {
    // With `._` macOS keeps attributes on a disk that has no place for them.
    let bytes = name.as_bytes();
    let name = OsStr::from_bytes(bytes.strip_prefix(b"._").unwrap_or(bytes));
    // A move on a disk that knows no exchange makes names such as `old 1` for a moment.
    let [new, aside] = [NEW, ASIDE].map(|ours| {
        let rest = name.as_bytes().strip_prefix(ours.as_bytes());
        rest.is_some_and(|rest| match rest {
            [] => true,
            [b' ', number @ ..] => !number.is_empty() && number.iter().all(u8::is_ascii_digit),
            _ => false,
        })
    });
    new || aside
        || own::is_name(name, OsStr::new(TRIAL))
        || name == OWNER
        // Finder makes it in each folder that a person looks at.
        || name == ".DS_Store"
}

/// Removes our folders beside the app. One user runs one app at a time, so nobody needs them.
fn remove_old(app: &Path) -> io::Result<()> {
    let mut first = Ok(());
    for (folder, path) in folders(app)? {
        first = first.and(own::remove(folder, &path));
    }
    first
}

/// Copies the program and brings it to the disk, with the rights that the person gave the old one.
///
/// An `AppImage` reads itself, so its owner can always read and start the new one. Nobody outside the group can
/// write it.
#[cfg(not(target_os = "macos"))]
fn copy(mut from: File, to: &Path, old: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let rights = fs::metadata(old)?.permissions().mode() & 0o775;
    let mut copy = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(to)?;
    io::copy(&mut from, &mut copy)?;
    // A disk that keeps no rights can refuse this, and give the same ones to every file.
    if let Err(error) = copy.set_permissions(Permissions::from_mode(rights | 0o500))
        && copy.metadata()?.permissions().mode() & 0o500 != 0o500
    {
        return Err(error);
    }
    flush_file(&copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_an_update_makes_is_of_one() {
        let is = |name: &str| is_of_an_update(OsStr::new(name));
        for name in ["new", "old", "old 1", "new 12", "._new", ".DS_Store", OWNER] {
            assert!(is(name), "{name}");
        }
        for name in [
            "news",
            "old 1.txt",
            "old ",
            "old1",
            "beach",
            "._beach",
            "New",
        ] {
            assert!(!is(name), "{name}");
        }
    }
}
