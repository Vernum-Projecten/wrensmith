// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Disks of other kinds, which the tests make with the tool of macOS. That takes some seconds, so only
//! `cargo nextest run -p wrensmith_project --run-ignored only disks` runs them.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use wrensmith_project::trust::{Trust, TrustEnded, TrustFile, TrustedProject};
use wrensmith_project::{Build, Folders, move_to_free_place, swap};

use crate::trust::place::{GAME, question};
use crate::{Outcome, write};

/// A disk that is connected until it is dropped.
struct Disk {
    at: PathBuf,
    image: PathBuf,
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

fn create(kind: &str, image: &Path) -> Outcome {
    let words = ["create", "-size", "40m", "-fs", kind, "-layout", "NONE"];
    hdiutil(&words, &[image])
}

impl Disk {
    fn make(kind: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let around = tempfile::tempdir()?;
        let (image, at) = (around.path().join("disk.dmg"), around.path().join("disk"));
        fs::create_dir_all(&at)?;
        create(kind, &image)?;
        let disk = Self {
            at,
            image,
            _around: around,
        };
        disk.connect(&disk.image)?;
        Ok(disk)
    }

    fn connect(&self, image: &Path) -> Outcome {
        hdiutil(&["attach", "-nobrowse", "-mountpoint"], &[&self.at, image])
    }

    fn disconnect(&self) -> Outcome {
        hdiutil(&["detach", "-force"], &[&self.at])
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _gone = self.disconnect();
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

/// Two copies of a project with the same id, each on a disk of its own. The first one is connected.
struct Two {
    disk: Disk,
    other: PathBuf,
    folders: Folders,
    file: TrustFile,
    project: TrustedProject,
    _app: tempfile::TempDir,
}

impl Two {
    fn make(kind: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let app = tempfile::tempdir()?;
        let disk = Disk::make(kind)?;
        let other = disk.image.with_file_name("other.dmg");
        create(kind, &other)?;
        for next in [&other, &disk.image] {
            disk.disconnect()?;
            disk.connect(next)?;
            write(&disk.at.join("game/Cargo.toml"), GAME)?;
            let id = "version = 1\n[project]\nid = \"0123456789abcdef0123456789abcdef\"\n";
            write(&disk.at.join("game/wrensmith.toml"), id)?;
        }
        let folders = Folders::inside(app.path(), Build::Release);
        let file = TrustFile::new(&folders);
        let granted = file.user_trusts(&question(&disk.at.join("game"))?)?;
        granted.remembered?;
        Ok(Self {
            disk,
            other,
            folders,
            file,
            project: granted.project,
            _app: app,
        })
    }

    fn is_trusted_by(&self, file: &TrustFile) -> Result<bool, Box<dyn std::error::Error>> {
        let answer = file.look_up(&question(&self.disk.at.join("game"))?)?;
        Ok(matches!(answer, Trust::Trusted(_)))
    }
}

#[test]
#[ignore = "it makes disks"]
fn another_disk_in_the_place_of_a_trusted_one_is_asked_about() -> Outcome {
    for (kind, ended) in [
        ("MS-DOS", TrustEnded::DiskWasAway),
        ("ExFAT", TrustEnded::DiskWasAway),
        ("HFS+", TrustEnded::AnotherFolder),
        ("APFS", TrustEnded::AnotherFolder),
    ] {
        let two = Two::make(kind)?;
        assert_eq!(two.project.still_holds(), Ok(()), "{kind}");
        // Nobody looked while no disk was there.
        two.disk.disconnect()?;
        two.disk.connect(&two.other)?;
        assert_eq!(two.project.still_holds(), Err(ended), "{kind}");
        assert!(!two.is_trusted_by(&two.file)?, "{kind}");
    }
    Ok(())
}

#[test]
#[ignore = "it makes disks"]
fn a_disk_that_comes_back_is_asked_about_only_when_it_says_too_little() -> Outcome {
    for (kind, lasts) in [
        ("MS-DOS", false),
        ("ExFAT", false),
        ("HFS+", true),
        ("APFS", true),
    ] {
        let two = Two::make(kind)?;
        two.disk.disconnect()?;
        assert_eq!(two.project.still_holds(), Err(TrustEnded::Away), "{kind}");
        two.disk.connect(&two.disk.image)?;
        assert_eq!(two.project.still_holds().is_ok(), lasts, "{kind}");
        assert_eq!(two.is_trusted_by(&two.file)?, lasts, "{kind}");
        let next_start = TrustFile::new(&two.folders);
        assert_eq!(two.is_trusted_by(&next_start)?, lasts, "{kind}");
    }
    Ok(())
}
