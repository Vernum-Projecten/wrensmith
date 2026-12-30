// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Disks of other kinds, which the tests make with the tool of macOS. That takes some seconds, so only
//! `cargo nextest run -p wrensmith_project --run-ignored only disks` runs them.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use wrensmith_project::{move_to_free_place, swap};

use crate::Outcome;

/// A disk that is connected until it is dropped.
struct Disk {
    at: PathBuf,
    _around: tempfile::TempDir,
}

#[expect(clippy::disallowed_types, reason = "only the system makes disks")]
fn hdiutil(words: &[&str], paths: &[&Path]) -> Outcome {
    let mut command = std::process::Command::new("/usr/bin/hdiutil");
    let done = command.args(words).args(paths).output()?;
    let is_done = done.status.success();
    is_done
        .then_some(())
        .ok_or_else(|| format!("{done:?}").into())
}

impl Disk {
    fn make(kind: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let around = tempfile::tempdir()?;
        let (image, at) = (around.path().join("disk.dmg"), around.path().join("disk"));
        fs::create_dir_all(&at)?;
        let words = ["create", "-size", "40m", "-fs", kind, "-layout", "NONE"];
        hdiutil(&words, &[&image])?;
        let disk = Self {
            at,
            _around: around,
        };
        hdiutil(&["attach", "-nobrowse", "-mountpoint"], &[&disk.at, &image])?;
        Ok(disk)
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _gone = hdiutil(&["detach", "-force"], &[&self.at]);
    }
}

/// On macOS before 27.2 a disk with FAT writes over the old file when it is asked to exchange two.
#[test]
#[ignore = "it makes disks"]
fn no_file_is_lost_on_any_kind_of_disk() -> Outcome {
    for (kind, is_at_once) in [
        ("MS-DOS", false),
        ("ExFAT", false),
        ("HFS+", false),
        ("APFS", true),
    ] {
        let disk = Disk::make(kind)?;
        let [new, target, aside] = ["new", "target", "aside"].map(|name| disk.at.join(name));
        fs::write(&new, "new")?;
        fs::write(&target, "old")?;
        let old = swap(&new, &target, &aside).map_err(|error| format!("{kind}: {error:?}"))?;
        let text = fs::read(&old).map_err(|error| format!("{kind}: {error:?}"))?;
        assert_eq!(text, b"old", "{kind}");
        assert_eq!(fs::read(&target)?, b"new", "{kind}");
        assert_eq!(old == new, is_at_once, "{kind}");

        let taken = disk.at.join("taken");
        fs::write(&taken, "taken")?;
        let error = move_to_free_place(&target, &taken).err();
        let error = error.map(|error| error.kind());
        assert_eq!(error, Some(ErrorKind::AlreadyExists), "{kind}");
        assert_eq!(fs::read(&taken)?, b"taken", "{kind}");
        assert_eq!(fs::read(&target)?, b"new", "{kind}");
    }
    Ok(())
}
