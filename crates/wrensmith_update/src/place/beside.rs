// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::ffi::OsString;
#[cfg(not(target_os = "macos"))]
use std::fs::File;
use std::fs::Permissions;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::{fs, io};

use rustix::fs::{Access, access};
use semver::Version;
use tempfile::TempDir;
use wrensmith_project::{Swapped, flush_folder, swap};
#[cfg(not(target_os = "macos"))]
use wrensmith_project::{copy_to_new_file, flush_file};

#[cfg(target_os = "macos")]
use super::bundle;
use crate::{Next, Problem, Setup};

/// The old app has this name in our folder when the disk cannot swap. It waits there until the new one
/// stands at its place.
const ASIDE: &str = "old";

/// The library makes an empty file with this name beside the app, to see whether it can write there. It
/// removes the file at once and forgets it when the app ends in between.
const PROBE: &[u8] = b".gpui-updater-probe-";

/// A whole new version beside the app. Dropping it removes it.
#[derive(Debug)]
pub(crate) struct Prepared {
    folder: TempDir,
    new: PathBuf,
    app: PathBuf,
}

/// Says before a download whether the app can be replaced.
pub(crate) fn check(app: &Path) -> Result<(), Problem> {
    // To move a folder, a user needs the right to change the folder itself.
    access(app, Access::WRITE_OK).map_err(|error| Problem::of_the_system(error.into()))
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
    for folder in folders(app)? {
        let aside = folder.join(ASIDE);
        if aside.symlink_metadata().is_ok() {
            return fs::rename(aside, app);
        }
    }
    Ok(())
}

impl Prepared {
    pub(crate) fn new(
        package: &Path,
        app: &Path,
        version: &Version,
        setup: &Setup,
    ) -> Result<Self, Problem> {
        let folder = folder_beside(app).map_err(Problem::of_the_system)?;
        #[cfg(target_os = "macos")]
        let new = {
            let new = bundle::unpack(package, &folder.path().join("new"))?;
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
            let new = folder.path().join("new");
            copy(package, &new, app).map_err(Problem::of_the_system)?;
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
        for other in beside {
            tracing::warn!(other = %other.display(), "somebody saved another app in the same moment");
        }
        match old {
            Ok(old) => tracing::debug!(old = %old.display(), "the new version took its place"),
            Err(error) => {
                if aside.symlink_metadata().is_ok() {
                    // It holds the only old app, and the next start brings that back.
                    let _kept = self.folder.keep();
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

/// How the names of our folders beside the app begin. Another user can have one too.
fn prefix(app: &Path) -> io::Result<OsString> {
    let mut prefix = OsString::from(".");
    prefix.push(app.file_name().ok_or(io::ErrorKind::InvalidInput)?);
    prefix.push(format!(".update-{}-", rustix::process::getuid().as_raw()));
    Ok(prefix)
}

/// Makes a folder beside the app, on the same disk. Only this user can open it.
fn folder_beside(app: &Path) -> io::Result<TempDir> {
    let around = app.parent().ok_or(io::ErrorKind::InvalidInput)?;
    tempfile::Builder::new()
        .prefix(&prefix(app)?)
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in(around)
}

/// Finds our folders beside the app.
fn folders(app: &Path) -> io::Result<Vec<PathBuf>> {
    let prefix = prefix(app)?;
    let mut found = Vec::new();
    for entry in fs::read_dir(app.parent().ok_or(io::ErrorKind::InvalidInput)?)? {
        let entry = entry?;
        if entry.file_name().as_bytes().starts_with(prefix.as_bytes()) {
            found.push(entry.path());
        }
    }
    Ok(found)
}

/// Removes our folders beside the app. One user runs one app at a time, so nobody needs them.
fn remove_old(app: &Path) -> io::Result<()> {
    folders(app)?.iter().try_for_each(fs::remove_dir_all)?;
    for entry in fs::read_dir(app.parent().ok_or(io::ErrorKind::InvalidInput)?)? {
        let entry = entry?;
        let is_probe = entry.file_name().as_bytes().starts_with(PROBE);
        if is_probe
            && entry
                .metadata()
                .is_ok_and(|file| file.is_file() && file.len() == 0)
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Copies the program and brings it to the disk, with the rights that the person gave the old one.
///
/// An `AppImage` reads itself, so its owner can always read and start the new one. Nobody outside the group can
/// write it.
#[cfg(not(target_os = "macos"))]
fn copy(from: &Path, to: &Path, old: &Path) -> io::Result<()> {
    let rights = fs::metadata(old)?.permissions().mode() & 0o775;
    copy_to_new_file(from, to, || true)?;
    fs::set_permissions(to, Permissions::from_mode(rights | 0o500))?;
    flush_file(&File::open(to)?)
}
