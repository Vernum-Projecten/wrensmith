// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Another folder takes the place of the one that the person trusted, over a real connection.

use std::fs;

use wrensmith_link::app::AskError;
use wrensmith_link::message::{FolderFound, OpenProject, ProjectFolder, Refusal, UnsavedEdits};
use wrensmith_project::move_folder;
use wrensmith_project::trust::FolderMark;

use super::copy::{CHILDREN, Held, TRANSFORM, names};
use crate::desk::{Outcome, Room};

/// What a scene names comes from the disk much later than the scene, so the folder can be another one by then.
#[test]
fn nothing_of_another_folder_in_the_place_is_shown() -> Outcome {
    let room = Room::new()?;
    let game = room.game();
    let ours = game.with_file_name("ours");
    let write = |thing: &str| -> Outcome {
        fs::create_dir_all(game.join("assets"))?;
        fs::write(
            game.join("assets/nest.bsn"),
            format!("#{thing} {TRANSFORM}"),
        )?;
        Ok(())
    };
    write("Egg")?;
    let mut desk = room.start()?;
    let held = Held::new(&format!("#Top {TRANSFORM} {CHILDREN} [ :\"nest.bsn\" ]"))?;
    move_folder(&game, &ours)?;
    for found in [FolderFound::Nothing, FolderFound::Another] {
        if found == FolderFound::Another {
            write("Stranger")?;
        }
        held.show(&mut desk)?;
        desk.wait_to_hear(found)?;
        assert_eq!(names(&mut desk), ["Top"], "{found:?}");
    }
    move_folder(&game, &game.with_file_name("other"))?;
    move_folder(&ours, &game)?;
    held.show(&mut desk)?;
    desk.wait("the trusted folder", |desk| names(desk) == ["Egg", "Top"])
}

#[test]
fn a_project_opens_only_with_the_mark_of_its_folder() -> Outcome {
    let room = Room::new()?;
    let mut desk = room.start()?;
    let game = room.game().canonicalize()?;
    let mark = FolderMark::of(&game, false).ok_or("a folder without a mark")?;
    move_folder(&game, &game.with_file_name("ours"))?;
    fs::create_dir_all(game.join("assets"))?;
    let opened = desk.ask(OpenProject {
        folder: ProjectFolder::new(&*game, mark)?,
        unsaved: UnsavedEdits::Keep,
    });
    assert_eq!(opened, Err(AskError::Refused(Refusal::NotTheTrustedFolder)));
    let shown = Held::new("#Top")?.show(&mut desk);
    assert_eq!(shown, Err(AskError::Refused(Refusal::NoProject)));
    Ok(())
}
