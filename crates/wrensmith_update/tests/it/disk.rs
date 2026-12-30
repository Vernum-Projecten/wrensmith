// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small disk of its own for a test. macOS lets everybody make one. On Linux and Windows CI makes it, and
//! gives its place in `WRENSMITH_SMALL_DISK`.

use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::{
    error::Error,
    fs::{self, File},
    path::Path,
};

#[cfg(target_os = "macos")]
use crate::package::macos::tool;

pub(crate) const VARIABLE: &str = "WRENSMITH_SMALL_DISK";

/// A small disk. On macOS it is of the kind that the test asks for, and goes away with this value.
pub(crate) struct Disk {
    pub(crate) place: PathBuf,
    /// The system frees it when the test is killed, and then the next test takes the disk away.
    #[cfg(target_os = "macos")]
    _held: File,
    #[cfg(target_os = "macos")]
    _folder: tempfile::TempDir,
}

#[cfg(target_os = "macos")]
impl Disk {
    pub(crate) fn find(kind: &str) -> Result<Option<Self>, Box<dyn Error>> {
        let all = std::env::temp_dir().join("wrensmith_update-disks");
        fs::create_dir_all(&all)?;
        // One at a time, because `hdiutil` fails at times when two of them make a disk.
        let turn = File::create(all.join("turn"))?;
        turn.lock()?;
        take_away_old(&all)?;
        let folder = tempfile::tempdir_in(&all)?;
        let held = File::create(folder.path().join("held"))?;
        held.lock()?;
        let (image, place) = (folder.path().join("disk.dmg"), folder.path().join("disk"));
        fs::create_dir_all(&place)?;
        let image = image.display().to_string();
        let create = ["create", "-size", "40m", "-fs", kind, "-volname", "small"];
        tool("hdiutil", &[&create[..], &[&image]].concat())?;
        // From here on the value takes the disk away, also when the next step fails.
        let disk = Self {
            place,
            _held: held,
            _folder: folder,
        };
        let place = disk.place.display().to_string();
        let attach = ["attach", "-nobrowse", "-mountpoint", &place, &image];
        tool("hdiutil", &attach)?;
        Ok(Some(disk))
    }
}

/// Takes away the disks of tests that were killed.
#[cfg(target_os = "macos")]
fn take_away_old(all: &Path) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(all)? {
        let folder = entry?.path();
        let is_in_use = File::open(folder.join("held")).is_ok_and(|held| held.try_lock().is_err());
        if folder.is_dir() && !is_in_use {
            disconnect(&folder.join("disk"));
            // A disk that is still busy waits for the next test.
            let _gone = fs::remove_dir_all(folder);
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn disconnect(place: &Path) {
    let place = place.display().to_string();
    // It fails when nothing is connected there, and that is well.
    let _gone = tool("hdiutil", &["detach", "-force", &place]);
}

#[cfg(target_os = "macos")]
impl Drop for Disk {
    fn drop(&mut self) {
        disconnect(&self.place);
    }
}

#[cfg(not(target_os = "macos"))]
impl Disk {
    pub(crate) fn find(_kind: &str) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        match std::env::var_os(VARIABLE) {
            Some(place) => Ok(Some(Self {
                place: place.into(),
            })),
            None if std::env::var_os("CI").is_some() => {
                Err(format!("{VARIABLE} is missing").into())
            }
            None => Ok(None),
        }
    }
}
