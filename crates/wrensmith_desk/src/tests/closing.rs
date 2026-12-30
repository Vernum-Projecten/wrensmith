// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! No order of questions loses an edit that nobody threw away, or reaches another project.

use std::fs;

use tempfile::tempdir;
use wrensmith_link::message::{
    LoadScene, LookAtScene, PathInProject, ProjectFolder, Refusal, SaveScene, SceneEdit,
    ThingHolder, ThingPlace, Undo,
};
use wrensmith_project::ProjectRoot;

use super::{App, Outcome, Place, command, scene};
use crate::{Desk, DeskError, Unsaved, UnsavedScene};

const TEXT: &str = "#Door\n";
const SAVE: fn() -> SaveScene = || SaveScene { scene: scene() };

fn other() -> PathInProject {
    PathInProject::try_from("assets/b.bsn".to_owned()).expect("a path in a project")
}

fn add(app: &App) -> Outcome {
    app.edit(SceneEdit::Add {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: "#New".into(),
    })?;
    Ok(())
}

/// Returns the scenes that somebody has to be asked about.
fn asked<A: std::fmt::Debug>(answer: Result<A, DeskError>) -> Vec<UnsavedScene> {
    match answer {
        Err(DeskError::UnsavedEdits(scenes)) => scenes,
        other => panic!("{other:?}"),
    }
}

fn names(scenes: &[UnsavedScene]) -> Vec<&str> {
    scenes.iter().map(|scene| scene.scene().as_str()).collect()
}

#[test]
fn closing_waits_for_a_save_and_never_loses_an_edit() -> Outcome {
    let place = Place::with(TEXT)?;
    fs::write(place.file().with_file_name("b.bsn"), TEXT)?;
    let app = place.start()?;
    let close = || app.project.close_scene(scene(), Unsaved::Keep);
    add(&app)?;
    let edited = app.text();
    let (saved, closed) = (app.begin(SAVE()), close());
    assert!(!saved.wait()?.is_unsaved);
    closed.wait()?;
    assert_eq!(place.read()?, edited, "it waits for the save");

    app.ask(LoadScene { scene: scene() })?;
    add(&app)?;
    let edited = app.text();
    place.write("#Another\n")?;
    for rounds in 0..6 {
        let saved = app.begin(SAVE());
        (0..rounds).for_each(|_| drop(app.state()));
        app.ask(LoadScene { scene: other() })?;
        assert_eq!(names(&asked(close().wait())), ["assets/a.bsn"]);
        let changed = DeskError::Refused(Refusal::FileChanged);
        assert_eq!(saved.wait(), Err(changed), "after {rounds} rounds");
    }
    let (_, closed) = (app.begin(SAVE()), app.project.close(Unsaved::Keep));
    asked(closed.wait());
    let folder = place.project()?;
    let (_, opened) = (
        app.begin(SAVE()),
        app.desk.open_project(folder, Unsaved::Keep),
    );
    asked(opened.wait());
    assert_eq!(app.text(), edited, "the edits are still there");
    app.wait_for_kept(&place, 1)?;
    app.throw_away()?;
    app.wait_for_kept(&place, 0)?;
    assert_eq!(place.read()?, "#Another\n");
    Ok(())
}

/// While the person thinks about one scene, an agent goes on.
#[test]
fn only_the_edits_that_the_person_saw_are_thrown_away() -> Outcome {
    let place = Place::with(TEXT)?;
    fs::write(place.file().with_file_name("b.bsn"), TEXT)?;
    let app = place.start()?;
    let throw = |scenes: &[UnsavedScene]| Unsaved::ThrowAway(scenes.to_vec());
    let close_scene = |unsaved| app.project.close_scene(scene(), unsaved).wait();
    add(&app)?;
    let seen = asked(app.project.close(Unsaved::Keep).wait());

    // The same scene has one more edit, or one less.
    add(&app)?;
    let newer = asked(close_scene(throw(&seen)));
    app.ask(Undo { scene: scene() })?;
    let newest = asked(close_scene(throw(&newer)));

    // Another scene has one.
    app.ask(LoadScene { scene: other() })?;
    let edit = SceneEdit::Add {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: "#New".into(),
    };
    app.ask(command(other(), vec![edit]))?;
    let both = asked(app.project.close(throw(&newest)).wait());
    assert_eq!(names(&both), ["assets/a.bsn", "assets/b.bsn"]);
    asked(
        app.desk
            .open_project(place.project()?, throw(&newest))
            .wait(),
    );

    // The scene is the same again, and its edits are new ones.
    close_scene(throw(&newest))?;
    app.ask(LoadScene { scene: scene() })?;
    for _ in 0..3 {
        add(&app)?;
        asked(close_scene(throw(&newest)));
    }
    let all = asked(app.project.close(Unsaved::Keep).wait());
    app.project.close(throw(&all)).wait()?;
    assert_eq!(place.read()?, TEXT);
    Ok(())
}

/// Both projects have a scene with this name.
#[test]
fn a_question_never_reaches_another_project() -> Outcome {
    let place = Place::with(TEXT)?;
    let next = Place::with("#Next\n")?;
    let app = place.start()?;
    let look = || LookAtScene { scene: scene() };
    add(&app)?;
    asked(app.desk.open_project(next.project()?, Unsaved::Keep).wait());
    assert!(app.state()?.is_unsaved, "the old one is still open");
    app.throw_away()?;
    // It is asked before anybody knows whether the next one opens.
    let opening = app.desk.open_project(next.project()?, Unsaved::Keep);
    let late = app.begin(LoadScene { scene: scene() });
    let project = opening.wait()?;
    assert_eq!(late.wait(), Err(DeskError::OtherProject));
    project.ask(LoadScene { scene: scene() }).wait()?;
    assert_eq!(app.text(), "#Next\n");
    assert_eq!(app.ask(look()), Err(DeskError::OtherProject));
    let closed = app.project.close(Unsaved::Keep).wait();
    assert_eq!(closed, Err(DeskError::OtherProject));
    project.ask(look()).wait()?;

    // The same folder again is another project too.
    let again = app
        .desk
        .open_project(next.project()?, Unsaved::Keep)
        .wait()?;
    assert_eq!(project.ask(look()).wait(), Err(DeskError::OtherProject));
    let missing = again.ask(look()).wait();
    assert_eq!(missing, Err(DeskError::Refused(Refusal::SceneNotOpen)));
    Ok(())
}

/// The old one closes also when the next one cannot open.
#[test]
fn a_project_that_is_gone_does_not_open() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let gone = tempdir()?;
    let folder = ProjectFolder::from(&ProjectRoot::open(gone.path())?);
    gone.close()?;
    let opened = app.desk.open_project(folder, Unsaved::Keep).wait();
    let Err(DeskError::Refused(Refusal::ProjectNotReadable { .. })) = opened else {
        return Err(format!("{opened:?}").into());
    };
    let state = app.ask(LookAtScene { scene: scene() });
    assert_eq!(state, Err(DeskError::OtherProject));
    Ok(())
}

#[test]
fn closing_the_desk_keeps_the_newest_edits() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    add(&app)?;
    let edited = app.text();
    app.desk.close();
    assert_eq!(place.kept(), 1);
    assert_eq!(
        app.ask(LookAtScene { scene: scene() }),
        Err(DeskError::Closed)
    );
    drop(app);
    // Dropping the last one closes it too.
    let App { desk, project } = place.start()?;
    drop(desk);
    project.ask(Undo { scene: scene() }).wait()?;
    add(&App {
        desk: Desk::open(None)?,
        project: project.clone(),
    })?;
    drop(project);
    let app = place.start()?;
    assert_eq!(app.text(), edited);
    assert!(!app.ask(SAVE())?.is_unsaved);
    Ok(())
}
