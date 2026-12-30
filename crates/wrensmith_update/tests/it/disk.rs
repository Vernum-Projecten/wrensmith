// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A small disk of its own for a test. macOS lets everybody make one. On Linux and Windows CI makes it, and
//! gives its place in `WRENSMITH_SMALL_DISK`.

#[cfg(target_os = "macos")]
use std::fs;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
use crate::package::macos::tool;

pub(crate) const VARIABLE: &str = "WRENSMITH_SMALL_DISK";

/// A small disk. On macOS it is of the kind that the test asks for, and goes away with this value.
pub(crate) struct Disk {
    pub(crate) place: PathBuf,
    #[cfg(target_os = "macos")]
    _folder: tempfile::TempDir,
}

#[cfg(target_os = "macos")]
impl Disk {
    pub(crate) fn find(kind: &str) -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let text = |name: &str| folder.path().join(name).display().to_string();
        let (image, place) = (text("disk.dmg"), text("disk"));
        fs::create_dir_all(&place)?;
        tool(
            "hdiutil",
            &[
                "create", "-size", "40m", "-fs", kind, "-volname", "small", &image,
            ],
        )?;
        tool(
            "hdiutil",
            &[
                "attach",
                "-quiet",
                "-nobrowse",
                "-mountpoint",
                &place,
                &image,
            ],
        )?;
        Ok(Some(Self {
            place: place.into(),
            _folder: folder,
        }))
    }
}

#[cfg(target_os = "macos")]
impl Drop for Disk {
    fn drop(&mut self) {
        let place = self.place.display().to_string();
        drop(tool("hdiutil", &["detach", "-quiet", "-force", &place]));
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
