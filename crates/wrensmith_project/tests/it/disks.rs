// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Disks of other kinds, which the tests make. That needs the rights of an administrator on Linux and
//! Windows, so only `cargo nextest run -p wrensmith_project --run-ignored only disks` runs them.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use wrensmith_project::trust::{Trust, TrustEnded, TrustFile, TrustedProject};
use wrensmith_project::{Build, Folders, move_to_free_place, swap};
use wrensmith_test_disks::{Disk, Kind};

use crate::trust::place::{GAME, question};
use crate::{Outcome, write};

/// Makes a disk that is gone when the folder around it goes.
fn make(kind: Kind) -> Result<(Disk, tempfile::TempDir), Box<dyn std::error::Error>> {
    let around = tempfile::tempdir()?;
    let at = around.path().join("disk");
    Ok((
        Disk::make(kind, &around.path().join("one.dmg"), at)?,
        around,
    ))
}

fn all_kinds() -> impl Iterator<Item = Kind> {
    Kind::COARSE.iter().copied().chain([Kind::Usual])
}

/// On Windows the number of the disk is in the mark, so every disk says enough there.
fn says_little(kind: Kind) -> bool {
    !cfg!(windows) && Kind::UNSURE.contains(&kind)
}

/// On macOS before 27.2 a disk with FAT writes over the old file when it is asked to exchange two.
#[test]
#[ignore = "it makes disks"]
fn no_file_is_lost_on_any_kind_of_disk() -> Outcome {
    for kind in all_kinds() {
        let (disk, _around) = make(kind)?;
        let [new, target, aside] = ["new", "target", "aside"].map(|name| disk.at.join(name));
        fs::write(&new, "new")?;
        fs::write(&target, "old")?;
        let old = swap(&new, &target, &aside).map_err(|error| format!("{kind:?}: {error:?}"))?;
        let text = fs::read(&old).map_err(|error| format!("{kind:?}: {error:?}"))?;
        assert_eq!(text, b"old", "{kind:?}");
        assert_eq!(fs::read(&target)?, b"new", "{kind:?}");
        if cfg!(target_os = "macos") {
            assert_eq!(old == new, kind == Kind::Usual, "{kind:?}");
        }

        let taken = disk.at.join("taken");
        fs::write(&taken, "taken")?;
        let error = move_to_free_place(&target, &taken).err();
        let error = error.map(|error| error.kind());
        assert_eq!(error, Some(ErrorKind::AlreadyExists), "{kind:?}");
        assert_eq!(fs::read(&taken)?, b"taken", "{kind:?}");
        assert_eq!(fs::read(&target)?, b"new", "{kind:?}");
    }
    Ok(())
}

/// Two copies of a project with the same id, each on a disk of its own. The first one is connected.
struct Two {
    disk: Disk,
    other: PathBuf,
    /// Where the project is on the disk. Nothing is the first folder.
    at: &'static str,
    folders: Folders,
    file: TrustFile,
    project: TrustedProject,
    _around: tempfile::TempDir,
}

impl Two {
    fn make(kind: Kind, at: &'static str) -> Result<Self, Box<dyn std::error::Error>> {
        let (disk, around) = make(kind)?;
        let put_project = |disk: &Disk| {
            write(&disk.at.join(at).join("Cargo.toml"), GAME)?;
            let id = "version = 1\n[project]\nid = \"0123456789abcdef0123456789abcdef\"\n";
            write(&disk.at.join(at).join("wrensmith.toml"), id)
        };
        put_project(&disk)?;
        let place = around.path().join("place of the other");
        let other = Disk::make(kind, &around.path().join("two.dmg"), place)?;
        put_project(&other)?;
        other.take_away()?;
        let folders = Folders::inside(&around.path().join("app"), Build::Release);
        let file = TrustFile::new(&folders);
        let granted = file.user_trusts(&question(&disk.at.join(at))?)?;
        granted.remembered?;
        Ok(Self {
            other: other.image().to_owned(),
            disk,
            at,
            folders,
            file,
            project: granted.project,
            _around: around,
        })
    }

    fn is_trusted_by(&self, file: &TrustFile) -> Result<bool, Box<dyn std::error::Error>> {
        let answer = file.look_up(&question(&self.disk.at.join(self.at))?)?;
        Ok(matches!(answer, Trust::Trusted(_)))
    }
}

#[test]
#[ignore = "it makes disks"]
fn another_disk_in_the_place_of_a_trusted_one_is_asked_about() -> Outcome {
    for kind in all_kinds() {
        for at in ["game", ""] {
            let two = Two::make(kind, at)?;
            assert_eq!(two.project.still_holds(), Ok(()), "{kind:?} {at:?}");
            // Nobody looked while no disk was there.
            two.disk.take_away()?;
            let place = two.disk.at.clone();
            let _other = Disk::connected(kind, two.other.clone(), place)?;
            let ended = if says_little(kind) {
                TrustEnded::DiskWasAway
            } else {
                TrustEnded::AnotherFolder
            };
            assert_eq!(two.project.still_holds(), Err(ended), "{kind:?} {at:?}");
            assert!(!two.is_trusted_by(&two.file)?, "{kind:?} {at:?}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "it makes disks"]
fn a_disk_that_comes_back_is_asked_about_only_when_it_says_too_little() -> Outcome {
    for kind in all_kinds() {
        for at in ["game", ""] {
            let lasts = !says_little(kind);
            let two = Two::make(kind, at)?;
            two.disk.take_away()?;
            let away = two.project.still_holds();
            assert_eq!(away, Err(TrustEnded::Away), "{kind:?} {at:?}");
            two.disk.connect()?;
            let is_held = two.project.still_holds().is_ok();
            assert_eq!(is_held, lasts, "{kind:?} {at:?}");
            assert_eq!(two.is_trusted_by(&two.file)?, lasts, "{kind:?} {at:?}");
            let next_start = TrustFile::new(&two.folders);
            assert_eq!(two.is_trusted_by(&next_start)?, lasts, "{kind:?} {at:?}");
        }
    }
    Ok(())
}
