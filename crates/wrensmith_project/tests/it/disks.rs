// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Disks of other kinds, which the tests make. That needs the rights of an administrator on Linux and
//! Windows, so only `cargo nextest run -p wrensmith_project --run-ignored only disks` runs them.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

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
        Disk::make(kind, 40, &around.path().join("one.dmg"), &at)?,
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

/// Copies a project as a person does it for a backup, with the moments of its folders.
#[expect(clippy::disallowed_types, reason = "only these tools copy the moments")]
fn copy_whole(from: &Path, to: &Path) -> Outcome {
    // The first folder of a disk takes no attributes on Windows, so there only the files come over.
    if cfg!(windows) && to.symlink_metadata().is_ok_and(|found| found.is_symlink()) {
        for file in from.read_dir()? {
            let file = file?;
            fs::copy(file.path(), to.join(file.file_name()))?;
        }
        return Ok(());
    }
    let mut command = std::process::Command::new(if cfg!(windows) {
        "robocopy"
    } else if cfg!(target_os = "macos") {
        "/usr/bin/ditto"
    } else {
        "cp"
    });
    if cfg!(target_os = "linux") {
        command.args(["--archive", "--no-target-directory"]);
        // FAT keeps no owner, and it says so.
        command.arg("--no-preserve=ownership");
    }
    // `robocopy` stumbles over a separator at the end.
    let to: PathBuf = to.components().collect();
    command.arg(from).arg(&to);
    if cfg!(windows) {
        // It would try a million times.
        command.args(["/E", "/COPY:DAT", "/DCOPY:DAT", "/R:1", "/W:1"]);
    }
    let done = command.output()?;
    // `robocopy` says with 1 to 7 what it did.
    let is_done = done
        .status
        .code()
        .is_some_and(|code| code == 0 || cfg!(windows) && code < 8);
    (is_done && to.join("Cargo.toml").is_file())
        .then_some(())
        .ok_or_else(|| format!("{done:?}").into())
}

/// A project on a disk, and a copy of it on another one. The first one is connected.
struct Two {
    disk: Disk,
    other: PathBuf,
    /// Where the project is on the disk. Nothing is the first folder.
    at: &'static str,
    folders: Folders,
    file: TrustFile,
    project: TrustedProject,
    around: tempfile::TempDir,
}

impl Two {
    fn make(kind: Kind, at: &'static str) -> Result<Self, Box<dyn std::error::Error>> {
        let (disk, around) = make(kind)?;
        let source = around.path().join("source");
        write(&source.join("Cargo.toml"), GAME)?;
        let id = "version = 1\n[project]\nid = \"0123456789abcdef0123456789abcdef\"\n";
        write(&source.join("wrensmith.toml"), id)?;
        copy_whole(&source, &disk.at.join(at))?;
        let place = around.path().join("place of the other");
        let other = Disk::make(kind, 40, &around.path().join("two.dmg"), &place)?;
        copy_whole(&source, &other.at.join(at))?;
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
            around,
        })
    }

    fn is_trusted_by(&self, file: &TrustFile) -> Result<bool, Box<dyn std::error::Error>> {
        let answer = file.look_up(&question(&self.disk.at.join(self.at))?)?;
        Ok(matches!(answer, Trust::Trusted(_)))
    }
}

/// Every kind of disk, with the project in a folder and as the first folder.
fn all_places() -> impl Iterator<Item = (Kind, &'static str)> {
    all_kinds().flat_map(|kind| [(kind, "game"), (kind, "")])
}

#[test]
#[ignore = "it makes disks"]
fn another_disk_in_the_place_of_a_trusted_one_is_asked_about() -> Outcome {
    for (kind, at) in all_places() {
        let two = Two::make(kind, at)?;
        assert_eq!(two.project.still_holds(), Ok(()), "{kind:?} {at:?}");
        // Nobody looked while no disk was there.
        two.disk.take_away()?;
        let other = Disk::connected(kind, &two.other, &two.disk.at)?;
        let ended = if says_little(kind) {
            TrustEnded::DiskWasAway
        } else {
            TrustEnded::AnotherFolder
        };
        assert_eq!(two.project.still_holds(), Err(ended), "{kind:?} {at:?}");
        assert!(!two.is_trusted_by(&two.file)?, "{kind:?} {at:?}");
        let next_start = TrustFile::new(&two.folders);
        assert!(!two.is_trusted_by(&next_start)?, "{kind:?} {at:?}");
        // The first one comes back, after the app saw the other one.
        other.take_away()?;
        two.disk.connect()?;
        let is_held = two.project.still_holds().is_ok();
        assert_eq!(is_held, !says_little(kind), "{kind:?} {at:?}");
    }
    Ok(())
}

#[test]
#[ignore = "it makes disks"]
fn a_disk_that_comes_back_is_asked_about_only_when_it_says_too_little() -> Outcome {
    for (kind, at) in all_places() {
        let lasts = !says_little(kind);
        let two = Two::make(kind, at)?;
        // The first time nobody looks while it is away.
        two.disk.take_away()?;
        two.disk.connect()?;
        let is_held = two.project.still_holds().is_ok();
        assert_eq!(is_held, lasts, "{kind:?} {at:?}");
        let again = two.file.user_trusts(&question(&two.disk.at.join(at))?)?;
        let project = again.project;
        assert_eq!(project.still_holds(), Ok(()), "{kind:?} {at:?}");
        two.disk.take_away()?;
        let away = project.still_holds();
        assert_eq!(away, Err(TrustEnded::Away), "{kind:?} {at:?}");
        two.disk.connect()?;
        assert_eq!(project.still_holds().is_ok(), lasts, "{kind:?} {at:?}");
        assert_eq!(two.is_trusted_by(&two.file)?, lasts, "{kind:?} {at:?}");
        let next_start = TrustFile::new(&two.folders);
        assert_eq!(two.is_trusted_by(&next_start)?, lasts, "{kind:?} {at:?}");
    }
    Ok(())
}

/// Nothing tells a copy of a whole disk apart when only one of the two is connected. The threat model names
/// this limit. Another program in it asks all the same.
#[test]
#[ignore = "it makes disks"]
fn a_copy_of_a_whole_disk_asks_about_other_programs_only() -> Outcome {
    let two = Two::make(Kind::Usual, "game")?;
    two.disk.take_away()?;
    let image = two
        .around
        .path()
        .join("copy")
        .with_extension(two.other.extension().ok_or("no end of the name")?);
    let _copy = two.disk.duplicate(&image, &two.disk.at)?;
    assert_eq!(two.project.still_holds(), Ok(()));
    let settings = two.disk.at.join("game/.cargo/config.toml");
    write(&settings, "build.rustc = \"other\"")?;
    assert_eq!(two.project.still_holds(), Err(TrustEnded::ProgramsChanged));
    Ok(())
}
