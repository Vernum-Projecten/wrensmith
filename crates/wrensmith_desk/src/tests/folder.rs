// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The folder that the person trusted is moved away, and another one stands in its place.

use std::fs;
use std::path::PathBuf;

use wrensmith_link::message::{
    Event, FolderFound, LoadScene, PathInProject, Refusal, SaveScene, SceneEdit, SceneFile,
    ThingNumber,
};
use wrensmith_project::move_folder;

use super::{App, Outcome, Place, scene};
use crate::{DeskError, Unsaved};

const TEXT: &str = "#Door Transform\n";
const OTHER: &str = "#Other Transform\n";

impl Place {
    fn game(&self) -> PathBuf {
        self.folder.path().join("game")
    }
}

/// Returns what the app heard about the folder since the last call.
fn found(app: &App) -> Vec<FolderFound> {
    let heard = app.heard().into_iter();
    let found = heard.filter_map(|event| match event {
        Event::FolderMissing { found } => Some(found),
        _ => None,
    });
    found.collect()
}

#[test]
fn another_folder_in_the_place_is_neither_read_nor_written() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let things = vec![ThingNumber(1)];
    app.edit(SceneEdit::Duplicate { things })?;
    let edited = app.text();
    let ours = place.game().with_file_name("ours");
    found(&app);
    move_folder(&place.game(), &ours)?;
    app.wait("a look at the file", |state| {
        state.file == SceneFile::Unknown
    })?;
    let refused = |answer, why| assert_eq!(answer, Err(DeskError::Refused(why)));
    let save = || SaveScene { scene: scene() };
    refused(app.ask(save()).map(drop), Refusal::FolderAway);
    assert_eq!(found(&app), [FolderFound::Nothing], "told once");

    fs::create_dir_all(place.game().join("assets"))?;
    place.write(OTHER)?;
    fs::write(place.game().join("assets/b.bsn"), OTHER)?;
    refused(app.ask(save()).map(drop), Refusal::NotTheTrustedFolder);
    let b = PathInProject::try_from("assets/b.bsn".to_owned())?;
    let load = LoadScene { scene: b };
    refused(app.ask(load).map(drop), Refusal::NotTheTrustedFolder);
    assert_eq!(found(&app), [FolderFound::Another]);
    assert_eq!(app.state()?.file, SceneFile::Unknown);
    assert_eq!(place.read()?, OTHER);
    assert_eq!(app.text(), edited, "the edits are still there");
    app.wait_for_kept(&place, 1)?;
    let copy = app.project.copy(scene()).wait()?.ok_or("no copy")?;
    let elsewhere = place.folder.path().join("copy.bsn");
    copy.save(&elsewhere)?;
    assert_eq!(fs::read_to_string(&elsewhere)?, edited);
    assert_eq!(place.read()?, OTHER);

    move_folder(&place.game(), &place.game().with_file_name("other"))?;
    move_folder(&ours, &place.game())?;
    app.wait("the trusted folder", |state| state.file == SceneFile::Known)?;
    app.ask(save())?;
    assert_eq!(place.read()?, edited);
    Ok(())
}

#[test]
fn a_project_opens_only_with_the_mark_of_its_folder() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let folder = place.project()?;
    move_folder(&place.game(), &place.game().with_file_name("ours"))?;
    fs::create_dir_all(place.game().join("assets"))?;
    place.write(TEXT)?;
    let opened = app.desk.open_project(folder, Unsaved::Keep).wait();
    let why = opened.map(drop);
    assert_eq!(why, Err(DeskError::Refused(Refusal::NotTheTrustedFolder)));
    Ok(())
}
