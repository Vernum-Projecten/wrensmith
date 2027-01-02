// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Another name for a scene, a copy of one, and who uses it.

use std::fs;
use std::time::Duration;

use wrensmith_link::message::{
    Event, LoadScene, PathInProject, Refusal, SaveScene, SceneEdit, ThingNumber, Undo,
};

use super::{App, Outcome, Place, command, scene, wait};
use crate::{DeskError, News};

fn named(name: &str) -> Outcome<PathInProject> {
    Ok(PathInProject::try_from(format!("assets/{name}"))?)
}

fn load(app: &App, scene: &PathInProject) -> Outcome {
    let scene = scene.clone();
    app.ask(LoadScene { scene })?;
    Ok(())
}

fn rename_thing(app: &App, scene: &PathInProject, name: &str) -> Outcome {
    let edit = SceneEdit::Rename {
        thing: ThingNumber(1),
        name: Some(name.into()),
    };
    app.ask(command(scene.clone(), vec![edit]))?;
    Ok(())
}

#[test]
fn an_open_scene_keeps_its_work_and_its_undo_under_another_name() -> Outcome {
    let place = Place::with("#Island")?;
    let app = place.start()?;
    rename_thing(&app, &scene(), "Rock")?;
    let beach = named("beach.bsn")?;
    app.project
        .rename_scene(scene(), beach.clone(), true)
        .wait()?;
    let file = place.file().with_file_name("beach.bsn");
    assert!(!place.file().exists());
    assert_eq!(fs::read_to_string(&file)?, "#Island");
    assert_eq!(app.text_of(&beach), "#Rock");
    // What is kept for a crash has the new name too.
    app.finish();
    assert_eq!(place.kept(), 1);
    app.ask(SaveScene {
        scene: beach.clone(),
    })?;
    assert_eq!(fs::read_to_string(&file)?, "#Rock");
    app.ask(Undo {
        scene: beach.clone(),
    })?;
    assert_eq!(app.text_of(&beach), "#Island");
    Ok(())
}

#[test]
fn the_scenes_that_use_it_follow_a_new_name() -> Outcome {
    let place = Place::with("#Island")?;
    let beside = |name: &str| place.file().with_file_name(name);
    fs::write(beside("closed.bsn"), "// mine\n:\"a.bsn\" #One\n")?;
    fs::write(
        beside("open.bsn"),
        "#Top Children [ :\"a.bsn\" -- @\"a.bsn\" ]",
    )?;
    fs::write(beside("busy.bsn"), ":\"a.bsn\" #Busy")?;
    fs::write(beside("other.bsn"), ":\"gone.bsn\"")?;
    let app = place.start()?;
    let (open, busy) = (named("open.bsn")?, named("busy.bsn")?);
    load(&app, &open)?;
    load(&app, &busy)?;
    rename_thing(&app, &busy, "Busier")?;
    let uses = app.project.who_uses(scene()).wait()?;
    assert_eq!(
        uses.scenes,
        [busy.clone(), named("closed.bsn")?, open.clone()]
    );
    app.project
        .rename_scene(scene(), named("b.bsn")?, true)
        .wait()?;
    assert_eq!(
        fs::read_to_string(beside("closed.bsn"))?,
        "// mine\n:\"b.bsn\" #One\n"
    );
    wait("the save of the open scene", || {
        let text = fs::read_to_string(beside("open.bsn"))?;
        Ok(text == "#Top Children [ :\"b.bsn\" -- @\"b.bsn\" ]")
    })?;
    // Nobody saves the work of a person for them.
    assert_eq!(app.text_of(&busy), ":\"b.bsn\" #Busier");
    assert_eq!(fs::read_to_string(beside("busy.bsn"))?, ":\"a.bsn\" #Busy");
    Ok(())
}

/// Half a rename would leave a game with a scene that is not there.
#[test]
fn nothing_is_renamed_when_a_scene_that_uses_it_cannot_be_written() -> Outcome {
    let place = Place::with("#Island")?;
    let beside = |name: &str| place.file().with_file_name(name);
    let uses = ":\"a.bsn\" #One";
    for name in ["c.bsn", "d.bsn"] {
        fs::write(beside(name), uses)?;
    }
    let may_write = fs::metadata(beside("d.bsn"))?.permissions();
    let mut may_read = may_write.clone();
    may_read.set_readonly(true);
    fs::set_permissions(beside("d.bsn"), may_read)?;
    let app = place.start()?;
    let renamed = app.project.rename_scene(scene(), named("b.bsn")?, true);
    let why = match renamed.wait() {
        Err(DeskError::Refused(Refusal::NotSaved { problem, .. })) => problem.as_str().to_owned(),
        other => format!("{other:?}"),
    };
    fs::set_permissions(beside("d.bsn"), may_write)?;
    assert!(why.contains("assets/d.bsn"), "{why}");
    assert!(place.file().exists() && !beside("b.bsn").exists());
    for name in ["c.bsn", "d.bsn"] {
        assert_eq!(fs::read_to_string(beside(name))?, uses);
    }
    Ok(())
}

#[test]
fn no_name_and_no_copy_goes_over_a_file() -> Outcome {
    let place = Place::with("#Island")?;
    let taken = place.file().with_file_name("taken.bsn");
    fs::write(&taken, "#Taken")?;
    let app = place.start()?;
    rename_thing(&app, &scene(), "Rock")?;
    let to = named("taken.bsn")?;
    assert!(
        app.project
            .rename_scene(scene(), to.clone(), true)
            .wait()
            .is_err()
    );
    assert!(app.project.copy_scene(scene(), vec![to]).wait().is_err());
    assert_eq!(fs::read_to_string(&taken)?, "#Taken");
    assert_eq!(app.text(), "#Rock");
    // A copy has what a person sees. The first name can be taken without anybody knowing it.
    let names = vec![scene(), named("copy.bsn")?, named("more.bsn")?];
    app.project.copy_scene(scene(), names).wait()?;
    assert!(!place.file().with_file_name("more.bsn").exists());
    let copy = place.file().with_file_name("copy.bsn");
    assert_eq!(fs::read_to_string(copy)?, "#Rock");
    assert_eq!(place.read()?, "#Island");
    Ok(())
}

/// The window with the question can go, and the thread with the files goes on.
#[test]
fn a_rename_ends_whoever_waits() -> Outcome {
    let place = Place::with("#Island")?;
    let app = place.start()?;
    rename_thing(&app, &scene(), "Rock")?;
    let beach = named("beach.bsn")?;
    app.look(|room| room.disk.rest(Duration::from_millis(300)));
    let renamed = app.project.rename_scene(scene(), beach.clone(), true);
    wait("the rename", || {
        Ok(app.look(|room| room.questions.is_open()))
    })?;
    drop(renamed);
    // This waits behind it.
    app.ask(SaveScene {
        scene: beach.clone(),
    })?;
    assert!(!place.file().exists());
    let file = place.file().with_file_name("beach.bsn");
    assert_eq!(fs::read_to_string(file)?, "#Rock");
    Ok(())
}

#[test]
fn a_scene_that_cannot_be_read_perhaps_uses_it() -> Outcome {
    let place = Place::with("#Island")?;
    fs::write(place.file().with_file_name("b.bsn"), "#Top")?;
    let app = place.start()?;
    assert!(!app.project.who_uses(scene()).wait()?.is_incomplete);
    fs::write(place.file().with_file_name("broken.bsn"), ":\"a.bsn\" [[")?;
    let uses = app.project.who_uses(scene()).wait()?;
    assert!(uses.scenes.is_empty() && uses.is_incomplete);
    Ok(())
}

#[test]
fn a_crash_right_after_a_rename_loses_no_work() -> Outcome {
    let place = Place::with("#Island")?;
    let app = place.start()?;
    rename_thing(&app, &scene(), "Rock")?;
    app.wait_for_kept(&place, 1)?;
    let beach = named("beach.bsn")?;
    app.project
        .rename_scene(scene(), beach.clone(), true)
        .wait()?;
    // What the rename wrote, and nothing that comes later by the clock.
    app.look(|room| room.disk.wait_for_writes().until_done());
    app.crash();
    assert_eq!(place.kept(), 1);
    let app = place.start_empty()?;
    load(&app, &beach)?;
    assert_eq!(app.text_of(&beach), "#Rock");
    Ok(())
}

/// The system lets a file be written and not its folder, which the check before does not see.
#[cfg(unix)]
#[test]
fn a_scene_gets_its_text_back_when_a_later_one_fails() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let place = Place::with("#Island")?;
    let beside = |name: &str| place.file().with_file_name(name);
    let uses = ":\"a.bsn\" #One";
    fs::create_dir_all(beside("locked"))?;
    for name in ["c.bsn", "locked/d.bsn"] {
        fs::write(beside(name), uses)?;
    }
    let app = place.start()?;
    let rights = |mode| fs::set_permissions(beside("locked"), fs::Permissions::from_mode(mode));
    rights(0o555)?;
    let renamed = app
        .project
        .rename_scene(scene(), named("b.bsn")?, true)
        .wait();
    rights(0o755)?;
    assert!(renamed.is_err());
    assert!(place.file().exists() && !beside("b.bsn").exists());
    assert_eq!(fs::read_to_string(beside("c.bsn"))?, uses);
    Ok(())
}

#[test]
fn a_scene_inside_itself_says_so_under_its_new_name_too() -> Outcome {
    let place = Place::with(":\"b.bsn\" #One")?;
    fs::write(place.file().with_file_name("b.bsn"), ":\"a.bsn\" #Two")?;
    let app = place.start()?;
    let told = |scene: &PathInProject| {
        let news = std::iter::from_fn(|| app.news.now());
        let mut problems = news.filter_map(|news| match news {
            News::Event(Event::Problem { scene, .. }) => scene,
            _ => None,
        });
        problems.any(|about| about == *scene)
    };
    wait("the problem", || Ok(told(&scene())))?;
    let c = named("c.bsn")?;
    app.project.rename_scene(scene(), c.clone(), true).wait()?;
    wait("the problem of the new name", || Ok(told(&c)))?;
    Ok(())
}
