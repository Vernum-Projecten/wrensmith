// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What stands in the place of a trusted project later.

use std::fs;

use wrensmith_project::look::look_at;
use wrensmith_project::trust::{
    AskBecause, FolderMark, FolderNow, OwnFolders, Trust, TrustEnded, TrustFile, TrustQuestion,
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
    assert_eq!(asks(&place.file, &place)?, AskBecause::DiskSaysLittle);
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
    assert_eq!(asks(&next, &place)?, AskBecause::DiskSaysLittle);
    // The user can take it back, as any other.
    place.file.forget(granted.project.root())?;
    assert_eq!(granted.project.still_holds(), Err(TrustEnded::TakenBack));
    assert_eq!(asks(&place.file, &place)?, AskBecause::DiskSaysLittle);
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
    assert_eq!(asks(&place.file, &place)?, AskBecause::DiskSaysLittle);
    // A new answer counts again.
    let again = place.file.user_trusts(&doubted(&place)?)?.project;
    assert_eq!(again.still_holds(), Ok(()));
    // Another folder on the same disk is told as that.
    fs::rename(place.game(), &away)?;
    place.write("Cargo.toml", GAME)?;
    assert_eq!(again.still_holds(), Err(TrustEnded::AnotherFolder));
    Ok(())
}
