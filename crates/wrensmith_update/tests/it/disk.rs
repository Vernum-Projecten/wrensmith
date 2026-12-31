// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small disk of its own for a test. macOS lets everybody make one. On Linux and Windows CI makes it, and
//! gives its place in `WRENSMITH_SMALL_DISK`.

use std::path::PathBuf;

#[cfg(target_os = "macos")]
use wrensmith_test_disks::Kind;

pub(crate) const VARIABLE: &str = "WRENSMITH_SMALL_DISK";

/// A small disk. On macOS it is of the kind that the test asks for, and goes away with this value.
pub(crate) struct Disk {
    pub(crate) place: PathBuf,
    #[cfg(target_os = "macos")]
    _connected: wrensmith_test_disks::Disk,
    #[cfg(target_os = "macos")]
    _folder: tempfile::TempDir,
}

#[cfg(target_os = "macos")]
impl Disk {
    pub(crate) fn find() -> Result<Option<Self>, Box<dyn std::error::Error>> {
        Self::make(Kind::Hfs).map(Some)
    }

    pub(crate) fn make(kind: Kind) -> Result<Self, Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let place = folder.path().join("disk");
        let image = folder.path().join("image");
        let disk = wrensmith_test_disks::Disk::make(kind, 80, &image, &place)?;
        Ok(Self {
            place,
            _connected: disk,
            _folder: folder,
        })
    }
}

#[cfg(not(target_os = "macos"))]
impl Disk {
    pub(crate) fn find() -> Result<Option<Self>, Box<dyn std::error::Error>> {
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
