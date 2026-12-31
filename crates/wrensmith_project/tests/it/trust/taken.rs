// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stands in the place of a trusted project later.

use std::fs;

use wrensmith_project::look::look_at;
use wrensmith_project::trust::{
    AnswerLasts, AskBecause, FolderMark, FolderNow, OwnFolders, Trust, TrustEnded, TrustFile,
    TrustQuestion,
};
use wrensmith_project::{Build, Folders};

use crate::{Outcome, link, write};

use super::place::{GAME, Place};

/// Asks as on a disk with FAT, whose marks say little.
fn doubted(place: &Place) -> Result<TrustQuestion, Box<dyn std::error::Error>> {
    let own = OwnFolders::default().doubting_disks();
    Ok(TrustQuestion::about(&look_at(&place.game())?, &own))
}

fn asks(file: &TrustFile, place: &Place) -> Result<AskBecause, Box<dyn std::error::Error>> {
    match file.look_up(&doubted(place)?)? {
        Trust::Trusted(_) => Err("it is trusted".into()),
        Trust::Ask(because) => Ok(because),
    }
}

#[test]
fn a_folder_that_is_away_is_not_another_one() -> Outcome {
    let place = Place::new()?;
    let project = place.file.user_trusts(&place.question()?)?.project;
    let mark = project.mark_of(&project.root().resolve("")?)?;
    let away = place.around.path().join("away");
    fs::rename(place.game(), &away)?;
    assert_eq!(project.still_holds(), Err(TrustEnded::Away));
    assert_eq!(mark.now(project.root().folder()), FolderNow::Away);
    // Linux leaves an empty folder where a disk was connected.
    fs::create_dir_all(place.game())?;
    assert_eq!(project.still_holds(), Err(TrustEnded::Away));
    assert_eq!(mark.now(project.root().folder()), FolderNow::Away);
    // As soon as something is in it, it is another project.
    write(&place.game().join("Cargo.toml"), GAME)?;
    assert_eq!(project.still_holds(), Err(TrustEnded::AnotherFolder));
    assert_eq!(mark.now(project.root().folder()), FolderNow::Another);
    fs::remove_dir_all(place.game())?;
    fs::rename(&away, place.game())?;
    assert_eq!(project.still_holds(), Ok(()));
    assert_eq!(mark.now(project.root().folder()), FolderNow::Same);
    place.trusted()?;
    Ok(())
}

#[test]
fn a_link_to_the_trusted_folder_is_another_one() -> Outcome {
    let place = Place::new()?;
    let project = place.file.user_trusts(&place.question()?)?.project;
    let own = project.mark_of(&project.root().resolve("")?)?;
    let away = place.around.path().join("away");
    fs::rename(place.game(), &away)?;
    assert!(own.fits(&FolderMark::open(&away)?));
    link(&away, &place.game())?;
    assert_eq!(project.is_the_folder(), Err(TrustEnded::AnotherFolder));
    let link = FolderMark::open(&place.game());
    assert!(link.map_or(true, |link| !own.fits(&link)));
    Ok(())
}

#[test]
fn a_part_of_the_project_has_a_mark_of_its_own() -> Outcome {
    let place = Place::new()?;
    place.write("game/Cargo.toml", GAME)?;
    let project = place.file.user_trusts(&place.question()?)?.project;
    let part = project.root().resolve("game")?;
    let mark = project.mark_of(&part)?;
    assert_eq!(mark.now(part.absolute()), FolderNow::Same);
    assert_eq!(mark.now(project.root().folder()), FolderNow::Another);
    fs::rename(place.game(), place.around.path().join("away"))?;
    assert_eq!(project.mark_of(&part), Err(TrustEnded::Away));
    Ok(())
}

#[test]
fn an_answer_about_a_disk_that_says_little_ends_with_the_app() -> Outcome {
    let place = Place::new()?;
    let question = doubted(&place)?;
    assert_eq!(question.answer_lasts(), AnswerLasts::UntilTheDiskGoes);
    assert_eq!(place.question()?.answer_lasts(), AnswerLasts::Always);
    assert_eq!(asks(&place.file, &place)?, AskBecause::NeverAsked);
    let granted = place.file.user_trusts(&doubted(&place)?)?;
    granted.remembered?;
    assert_eq!(granted.project.still_holds(), Ok(()));
    assert!(matches!(
        place.file.look_up(&doubted(&place)?)?,
        Trust::Trusted(_)
    ));
    // The next start finds nothing.
    assert!(!place.around.path().join("app/data/trust.toml").exists());
    let folders = Folders::inside(&place.around.path().join("app"), Build::Release);
    let next = TrustFile::new(&folders);
    assert_eq!(asks(&next, &place)?, AskBecause::NeverAsked);
    // The user can take it back, as any other.
    place.file.forget(granted.project.root())?;
    assert_eq!(granted.project.is_the_folder(), Err(TrustEnded::TakenBack));
    assert_eq!(granted.project.still_holds(), Err(TrustEnded::TakenBack));
    assert_eq!(asks(&place.file, &place)?, AskBecause::NeverAsked);
    Ok(())
}

#[test]
fn an_answer_about_a_disk_that_says_little_ends_when_it_was_away() -> Outcome {
    let place = Place::new()?;
    let project = place.file.user_trusts(&doubted(&place)?)?.project;
    let other_window = project.clone();
    let away = place.around.path().join("away");
    fs::rename(place.game(), &away)?;
    assert_eq!(project.still_holds(), Err(TrustEnded::Away));
    fs::rename(&away, place.game())?;
    for window in [&project, &other_window] {
        assert_eq!(window.is_the_folder(), Err(TrustEnded::DiskWasAway));
        assert_eq!(window.still_holds(), Err(TrustEnded::DiskWasAway));
    }
    assert_eq!(asks(&place.file, &place)?, AskBecause::DiskWasAway);
    // A new answer counts again.
    let again = place.file.user_trusts(&doubted(&place)?)?.project;
    assert_eq!(again.still_holds(), Ok(()));
    // Another folder on the same disk is told as that.
    fs::rename(place.game(), &away)?;
    place.write("Cargo.toml", GAME)?;
    assert_eq!(again.still_holds(), Err(TrustEnded::AnotherFolder));
    // The question says so too, and not only something about the disk.
    assert_eq!(asks(&place.file, &place)?, AskBecause::AnotherProject);
    Ok(())
}

/// The system can give the number of a deleted folder to the next one.
#[test]
fn an_answer_about_a_disk_that_says_little_ends_with_its_folder() -> Outcome {
    let place = Place::new()?;
    let project = place.file.user_trusts(&doubted(&place)?)?.project;
    let mark = project.mark_of(&project.root().resolve("")?)?;
    fs::remove_dir_all(place.game())?;
    place.write("Cargo.toml", GAME)?;
    assert_eq!(project.still_holds(), Err(TrustEnded::AnotherFolder));
    assert_eq!(mark.now(project.root().folder()), FolderNow::Another);
    assert_eq!(asks(&place.file, &place)?, AskBecause::AnotherProject);
    Ok(())
}

/// Between the look at a project and the question somebody can move another one into its place.
#[test]
fn a_question_about_two_folders_can_get_no_answer() -> Outcome {
    let place = Place::new()?;
    let look = look_at(&place.game())?;
    fs::rename(place.game(), place.around.path().join("away"))?;
    place.write("Cargo.toml", GAME)?;
    for own in [
        OwnFolders::default(),
        OwnFolders::default().doubting_disks(),
    ] {
        let question = TrustQuestion::about(&look, &own);
        assert_eq!(question.answer_lasts(), AnswerLasts::Never);
        assert!(place.file.user_trusts(&question).is_err());
    }
    Ok(())
}

/// Linux can need a moment to learn the UUID of a disk, and the file has the answer all the time.
#[test]
fn an_answer_in_the_file_is_not_called_new_on_a_disk_that_says_nothing_yet() -> Outcome {
    let place = Place::new()?;
    place.file.user_trusts(&place.question()?)?.remembered?;
    assert_eq!(asks(&place.file, &place)?, AskBecause::DiskWasAway);
    place.trusted()?;
    fs::rename(place.game(), place.around.path().join("away"))?;
    place.write("Cargo.toml", GAME)?;
    assert_eq!(asks(&place.file, &place)?, AskBecause::AnotherProject);
    Ok(())
}

/// The engine rests on such a mark, so it has to be as strict as the answer of the user.
#[test]
fn a_mark_for_another_process_ends_with_the_answer() -> Outcome {
    let place = Place::new()?;
    let away = place.around.path().join("away");
    let project = place.file.user_trusts(&doubted(&place)?)?.project;
    let folder = project.root().resolve("")?;
    let mark = String::from(project.mark_of(&folder)?);
    // It has the connection of the disk, because the answer has it.
    assert!(mark.contains('@'));
    fs::rename(place.game(), &away)?;
    // Asking for a mark is enough to see that the disk was away.
    assert_eq!(project.mark_of(&folder), Err(TrustEnded::Away));
    fs::rename(&away, place.game())?;
    assert_eq!(project.mark_of(&folder), Err(TrustEnded::DiskWasAway));
    assert_eq!(project.still_holds(), Err(TrustEnded::DiskWasAway));

    let project = place.file.user_trusts(&place.question()?)?.project;
    let mark = String::from(project.mark_of(&folder)?);
    assert!(!mark.contains('@'));
    fs::rename(place.game(), &away)?;
    place.write("Cargo.toml", GAME)?;
    assert_eq!(project.mark_of(&folder), Err(TrustEnded::AnotherFolder));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_folder_that_nobody_may_read_is_not_away() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let place = Place::new()?;
    let project = place.file.user_trusts(&doubted(&place)?)?.project;
    let rights = |mode| fs::set_permissions(place.game(), fs::Permissions::from_mode(mode));
    for mode in [0o000, 0o300] {
        rights(mode)?;
        let closed = project.is_the_folder();
        // The administrator may read everything.
        let may_read = fs::read_dir(place.game()).is_ok();
        rights(0o700)?;
        assert!(may_read || closed == Err(TrustEnded::Closed), "{closed:?}");
        // It was there all the time, so the answer goes on.
        assert_eq!(project.still_holds(), Ok(()));
    }
    Ok(())
}

/// The engine can see that the folder is missing, and it is back when the app looks.
#[test]
fn what_another_process_saw_ends_the_answer_too() -> Outcome {
    let place = Place::new()?;
    let project = place.file.user_trusts(&doubted(&place)?)?.project;
    assert_eq!(project.is_the_folder(), Ok(()));
    project.note_that_it_was_away();
    assert_eq!(project.is_the_folder(), Err(TrustEnded::DiskWasAway));
    assert_eq!(asks(&place.file, &place)?, AskBecause::DiskWasAway);
    // On a disk that says enough the same folder is known again.
    let project = place.file.user_trusts(&place.question()?)?.project;
    project.note_that_it_was_away();
    assert_eq!(project.still_holds(), Ok(()));
    place.trusted()?;
    Ok(())
}
