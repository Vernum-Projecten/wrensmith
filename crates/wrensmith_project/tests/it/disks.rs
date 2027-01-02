// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Disks of other kinds, which the tests make. That needs the rights of an administrator on Linux and
//! Windows, so only `cargo nextest run -p wrensmith_project --run-ignored only disks` runs them.

use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use wrensmith_project::trust::FolderMark;
use wrensmith_project::trust::{Trust, TrustEnded, TrustFile, TrustedProject};
use wrensmith_project::{
    Access, Build, Folders, ProjectRoot, SaveError, move_folder, move_to_free_place,
    save_in_project, swap,
};
use wrensmith_test_disks::{Disk, Kind, copy_whole};

use crate::saving::names;
use crate::trust::place::{GAME, question};
use crate::{Outcome, write};

/// Makes a disk and the folder around it. Keep them in this order: the last one goes first, and a folder with a disk in
/// it stays.
fn make(kind: Kind) -> Result<(tempfile::TempDir, Disk), Box<dyn std::error::Error>> {
    let around = tempfile::tempdir()?;
    let at = around.path().join("disk");
    let disk = Disk::make(kind, 40, &around.path().join("one.dmg"), &at)?;
    Ok((around, disk))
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
        let (_around, disk) = make(kind)?;
        let [new, target, aside] = ["new", "target", "aside"].map(|name| disk.at.join(name));
        fs::write(&new, "new")?;
        fs::write(&target, "old")?;
        let old = swap(&new, &target, &aside)
            .old
            .map_err(|error| format!("{kind:?}: {error:?}"))?;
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

/// Writes until nothing more fits, in ever smaller pieces.
fn fill(file: &Path) -> Outcome {
    let mut file = File::create(file)?;
    for size in [256 * 1024, 4096, 1] {
        let piece = vec![7; size];
        loop {
            match file.write_all(&piece).and_then(|()| file.sync_all()) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::StorageFull => break,
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(())
}

/// Scenes are saved this way. The person makes room, and the same save works.
#[test]
#[ignore = "it makes disks"]
fn a_full_disk_leaves_the_old_file_whole_on_any_kind_of_disk() -> Outcome {
    for kind in all_kinds() {
        let (_around, disk) = make(kind)?;
        let game = disk.at.join("game");
        let old = "#Old\n".repeat(100_000);
        write(&game.join("a.bsn"), &old)?;
        let place = ProjectRoot::open(&game)?.resolve("a.bsn")?;
        let new = "#New\n".repeat(200_000);
        let save = || {
            let look = || Ok::<_, SaveError>(true);
            save_in_project(&place, new.as_bytes(), Access::LikeOtherFiles, look)
        };
        let filler = disk.at.join("filler");
        fill(&filler)?;
        let before = names(&game)?;
        let refused = save();
        let Err(SaveError::Write { source, .. }) = &refused else {
            return Err(format!("{kind:?}: {refused:?}").into());
        };
        assert_eq!(source.kind(), ErrorKind::StorageFull, "{kind:?}");
        assert_eq!(fs::read_to_string(game.join("a.bsn"))?, old, "{kind:?}");
        assert_eq!(names(&game)?, before, "{kind:?}");
        fs::remove_file(&filler)?;
        save()?;
        assert_eq!(fs::read_to_string(game.join("a.bsn"))?, new, "{kind:?}");
    }
    Ok(())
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
        let (around, disk) = make(kind)?;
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

/// Cargo and the app save a file by moving it into its folder. On exFAT Linux then calls the folder new.
#[test]
#[ignore = "it makes disks"]
fn work_in_a_trusted_folder_ends_no_answer_on_any_kind_of_disk() -> Outcome {
    for (kind, at) in all_places() {
        let two = Two::make(kind, at)?;
        let folder = two.disk.at.join(at);
        let root = two.project.root();
        let mark = String::from(two.project.mark_of(&root.resolve("")?)?);
        let engine = ProjectRoot::open(&folder)?.trusted(FolderMark::try_from(mark)?)?;
        let read = || engine.resolve("Cargo.toml").map(|file| file.open().is_ok());
        let holds = |after: &str| -> Outcome {
            two.disk.forget()?;
            two.disk.forget()?;
            let name = format!("{kind:?} {at:?} after {after}");
            assert_eq!(two.project.still_holds(), Ok(()), "{name}");
            assert!(two.is_trusted_by(&two.file)?, "{name}");
            assert!(read()?, "{name}");
            Ok(())
        };
        holds("nothing")?;
        // FAT counts the moment in steps of two seconds.
        thread::sleep(Duration::from_millis(2100));
        fs::write(folder.join("part"), "")?;
        holds("a new file")?;
        fs::rename(folder.join("part"), folder.join("Cargo.lock"))?;
        holds("a file that was moved")?;
        fs::create_dir_all(folder.join("target"))?;
        fs::rename(folder.join("Cargo.lock"), folder.join("target/a"))?;
        fs::remove_dir_all(folder.join("target"))?;
        holds("a folder that is gone")?;
        // The engine knows the folder without the app.
        let Two {
            disk,
            project,
            file,
            ..
        } = two;
        drop((project, file));
        disk.forget()?;
        assert!(read()?, "{kind:?} {at:?}");
    }
    Ok(())
}

/// The question says that the answer counts until the app ends or the disk goes away.
#[test]
#[ignore = "it makes disks"]
fn an_answer_goes_on_after_the_project_closed_on_any_kind_of_disk() -> Outcome {
    for (kind, at) in all_places() {
        // The last one goes first, and the folder has to go after its disk.
        let Two {
            around: _around,
            disk,
            project,
            file,
            ..
        } = Two::make(kind, at)?;
        drop(project);
        disk.forget()?;
        disk.forget()?;
        let answer = file.look_up(&question(&disk.at.join(at))?)?;
        assert!(matches!(answer, Trust::Trusted(_)), "{kind:?} {at:?}");
    }
    Ok(())
}

#[test]
#[ignore = "it makes disks"]
fn two_folders_that_change_places_stay_two_on_any_kind_of_disk() -> Outcome {
    for kind in all_kinds() {
        let two = Two::make(kind, "game")?;
        let [game, other, aside] = ["game", "other", "aside"].map(|name| two.disk.at.join(name));
        copy_whole(&game, &other)?;
        let change = || -> Outcome {
            move_folder(&game, &aside)?;
            move_folder(&other, &game)?;
            move_folder(&aside, &other)?;
            two.disk.forget()
        };
        change()?;
        let ended = Err(TrustEnded::AnotherFolder);
        assert_eq!(two.project.still_holds(), ended, "{kind:?}");
        assert!(!two.is_trusted_by(&two.file)?, "{kind:?}");
        change()?;
        assert_eq!(two.project.still_holds(), Ok(()), "{kind:?}");
        fs::remove_dir_all(&game)?;
        move_folder(&other, &game)?;
        assert_eq!(two.project.still_holds(), ended, "{kind:?}");
    }
    Ok(())
}

/// An open folder would keep the disk busy, and the system would say so to a person who wants to take it.
#[cfg(unix)]
#[test]
#[ignore = "it makes disks"]
fn a_person_can_take_a_disk_away_while_its_project_is_trusted() -> Outcome {
    for kind in all_kinds() {
        let two = Two::make(kind, "game")?;
        let mark = two.project.mark_of(&two.project.root().resolve("")?)?;
        let engine = ProjectRoot::open(two.disk.at.join("game"))?.trusted(mark)?;
        two.disk
            .eject()
            .map_err(|error| format!("{kind:?}: {error}"))?;
        assert_eq!(two.project.still_holds(), Err(TrustEnded::Away), "{kind:?}");
        assert!(engine.resolve("Cargo.toml")?.open().is_err(), "{kind:?}");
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
