// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! No order of questions loses an edit that nobody threw away, or reaches another project.

use std::fs;
use std::time::Duration;

use tempfile::tempdir;
use wrensmith_link::message::{
    LoadScene, LookAtScene, PathInProject, Reason, ReasonCode, Refusal, SaveScene, SceneEdit,
    ThingHolder, ThingPlace, Undo,
};
use wrensmith_project::ProjectRoot;

use super::{App, Outcome, Place, command, folder_of, scene};
use crate::desk::{Look, Message};
use crate::{Desk, DeskError, SceneCopy, Unsaved, UnsavedScene};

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
    assert_eq!(app.project.unsaved().wait()?, seen);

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

/// The folder of the project can refuse a scene that fits elsewhere.
#[test]
fn a_copy_has_the_edits_and_leaves_the_scene_unsaved() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    assert!(app.project.copy(scene()).wait()?.is_none());
    add(&app)?;
    let copy = app.project.copy(scene()).wait()?.ok_or("no copy")?;
    let elsewhere = tempdir()?;
    let file = elsewhere.path().join("a.bsn");
    fs::write(&file, "old")?;
    copy.save(&file)?;
    assert_eq!(fs::read_to_string(&file)?, app.text());
    assert_eq!(place.read()?, TEXT);
    assert_eq!(app.project.unsaved().wait()?, [copy.of().clone()]);
    // A file stands where a folder has to be.
    let refused = copy.save(&file.join("a.bsn"));
    assert!(
        matches!(refused, Err(Refusal::NotSaved { .. })),
        "{refused:?}"
    );
    add(&app)?;
    let throw = |copy: &SceneCopy| Unsaved::ThrowAway(vec![copy.of().clone()]);
    asked(app.project.close_scene(scene(), throw(&copy)).wait());
    let copy = app.project.copy(scene()).wait()?.ok_or("no copy")?;
    app.project.close_scene(scene(), throw(&copy)).wait()?;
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
    let (project, _news) = opening.wait()?;
    assert_eq!(late.wait(), Err(DeskError::OtherProject));
    project.ask(LoadScene { scene: scene() }).wait()?;
    assert_eq!(app.text(), "#Next\n");
    assert_eq!(app.ask(look()), Err(DeskError::OtherProject));
    let closed = app.project.close(Unsaved::Keep).wait();
    assert_eq!(closed, Err(DeskError::OtherProject));
    project.ask(look()).wait()?;

    // The same folder again is another project too.
    let (again, _news) = app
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
    let folder = folder_of(&ProjectRoot::open(gone.path())?)?;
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
    app.desk.close().wait()?;
    assert_eq!(place.kept(), 1);
    assert_eq!(
        app.ask(LookAtScene { scene: scene() }),
        Err(DeskError::Closed)
    );
    drop(app);
    // Dropping the last one closes it too.
    let App {
        desk,
        project,
        news,
    } = place.start()?;
    drop(desk);
    project.ask(Undo { scene: scene() }).wait()?;
    add(&App {
        desk: Desk::open(None)?,
        project: project.clone(),
        news,
    })?;
    drop(project);
    let app = place.start()?;
    assert_eq!(app.text(), edited);
    assert!(!app.ask(SAVE())?.is_unsaved);
    Ok(())
}

/// Only the disk decides how long it takes, and the app can see what is still to come.
#[test]
fn closing_waits_for_a_slow_disk() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    add(&app)?;
    let edited = app.text();
    app.look(|room| room.disk.rest(Duration::from_millis(1500)));
    let closing = app.desk.close();
    super::wait("the scenes that are left", || {
        Ok(closing.left() == [scene()])
    })?;
    assert_eq!(place.kept(), 0);
    assert_eq!(closing.wait(), Ok(Vec::new()));
    assert_eq!(place.kept(), 1);
    assert_eq!(app.desk.close().wait(), Err(DeskError::Closed), "once more");
    assert_eq!(place.start()?.text(), edited);
    Ok(())
}

#[test]
fn closing_names_the_edits_that_are_not_written() -> Outcome {
    let place = Place::with(TEXT)?;
    // A file is in the way of the folder.
    fs::write(place.work(), "")?;
    let nowhere = Desk::open(None)?;
    let no_folder = "there is no folder for them";
    for (desk, has_folder) in [(Desk::open(Some(place.work()))?, true), (nowhere, false)] {
        let (project, news) = desk.open_project(place.project()?, Unsaved::Keep).wait()?;
        let app = App {
            desk,
            project,
            news,
        };
        app.ask(LoadScene { scene: scene() })?;
        add(&app)?;
        let edited = app.text();
        let closing = app.desk.close();
        let copies = closing.copies.recv_blocking()?;
        let texts: Vec<_> = copies.iter().map(|copy| copy.text.as_str()).collect();
        assert_eq!(texts, [edited], "the last way out");
        let missing = closing.wait()?;
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].scene, scene());
        let reason = &missing[0].reason;
        assert_eq!(reason.code, ReasonCode::WorkNotKept);
        let why = Reason::new(ReasonCode::WorkNotKept).with(no_folder);
        assert_eq!(*reason == why, !has_folder, "{reason:?}");
    }
    Ok(())
}

/// An agent that asks without an end hears that it has to wait.
#[test]
fn too_many_questions_are_refused_and_the_others_answered() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    app.desk.send(Message::Test(Look(Box::new(|_| {
        std::thread::sleep(Duration::from_millis(500));
    }))));
    let look = || LookAtScene { scene: scene() };
    let asked: Vec<_> = (0..2000).map(|_| app.begin(look())).collect();
    let answers = asked.into_iter().map(|asked| asked.wait().map(drop));
    let (answered, refused): (Vec<_>, Vec<_>) = answers.partition(Result::is_ok);
    assert!(answered.len() >= 256, "{}", answered.len());
    assert!(refused.len() > 1000, "{}", refused.len());
    let is_told = |answer: &Result<(), DeskError>| *answer == Err(DeskError::TooMany);
    assert!(refused.iter().all(is_told));
    assert!(!app.state()?.is_unsaved, "there is room again");
    Ok(())
}

#[test]
fn another_project_waits_for_a_save_of_the_one_before() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    add(&app)?;
    let edited = app.text();
    app.look(|room| room.disk.rest(Duration::from_millis(500)));
    let saved = app.begin(SAVE());
    let opened = app.desk.open_project(place.project()?, Unsaved::Keep);
    assert!(!saved.wait()?.is_unsaved);
    opened.wait()?;
    assert_eq!(place.read()?, edited);
    Ok(())
}
