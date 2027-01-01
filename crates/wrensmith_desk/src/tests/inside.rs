// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! No scene comes into itself, whatever is saved and whoever asks.

use std::fs;

use wrensmith_link::message::{
    CopyThings, LoadScene, PathInProject, ReasonCode, Refusal, SaveScene, SceneEdit, SceneEdited,
    ThingHolder, ThingPlace,
};

use super::{App, Outcome, Place, command, scene};
use crate::DeskError;

const LAST: ThingPlace = ThingPlace::LastIn(ThingHolder::Top);

/// Returns a project with these files beside its scene, which is open.
fn with(files: &[(&str, &str)]) -> Outcome<(Place, App)> {
    let place = Place::with("#Island")?;
    for (name, text) in files {
        fs::write(place.file().with_file_name(name), text)?;
    }
    let app = place.start()?;
    Ok((place, app))
}

fn named(name: &str) -> Outcome<PathInProject> {
    Ok(PathInProject::try_from(format!("assets/{name}"))?)
}

fn add(app: &App, into: &PathInProject, file: &str) -> Result<SceneEdited, DeskError> {
    let things = format!(":\"{file}\" #New").into();
    app.ask(command(
        into.clone(),
        vec![SceneEdit::Add {
            place: LAST,
            things,
        }],
    ))
}

/// The value is the scene that would be inside itself.
fn is_refused(answer: Result<SceneEdited, DeskError>, about: &str) {
    let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = answer else {
        panic!("{answer:?}");
    };
    let reason = reason.expect("a reason");
    assert_eq!(reason.code, ReasonCode::SceneInItself);
    assert_eq!(reason.values[0].as_str(), about);
}

#[test]
fn what_an_open_scene_has_counts_before_it_is_saved() -> Outcome {
    let (_place, app) = with(&[("town.bsn", "#Town")])?;
    let town = named("town.bsn")?;
    app.ask(LoadScene {
        scene: town.clone(),
    })?;
    add(&app, &town, "a.bsn")?;
    is_refused(add(&app, &scene(), "town.bsn"), "assets/a.bsn");
    // Without its work it has nothing in it any more.
    app.ask(wrensmith_link::message::Undo { scene: town })?;
    add(&app, &scene(), "town.bsn")?;
    Ok(())
}

/// The file still has what the open scene does not have any more.
#[test]
fn a_file_that_is_older_than_its_open_scene_does_not_count() -> Outcome {
    let (_place, app) = with(&[("town.bsn", "#Town :\"a.bsn\"")])?;
    is_refused(add(&app, &scene(), "town.bsn"), "assets/a.bsn");
    let town = named("town.bsn")?;
    app.ask(LoadScene {
        scene: town.clone(),
    })?;
    let things = vec![wrensmith_link::message::ThingNumber(1)];
    app.ask(command(town, vec![SceneEdit::Remove { things }]))?;
    add(&app, &scene(), "town.bsn")?;
    Ok(())
}

#[test]
fn a_thing_that_is_copied_brings_no_scene_into_itself() -> Outcome {
    let (place, app) = with(&[("town.bsn", "#Town :\"a.bsn\"")])?;
    let town = named("town.bsn")?;
    app.ask(LoadScene {
        scene: town.clone(),
    })?;
    let things = vec![wrensmith_link::message::ThingNumber(1)];
    let copied = app.ask(CopyThings {
        scene: town,
        things,
    })?;
    let paste = SceneEdit::Paste {
        place: LAST,
        things: copied.text,
    };
    let agent = app.project.for_agent();
    let pasted = agent.ask(command(scene(), vec![paste.clone()])).wait();
    is_refused(pasted, "assets/a.bsn");
    is_refused(app.ask(command(scene(), vec![paste])), "assets/a.bsn");
    app.ask(SaveScene { scene: scene() })?;
    assert_eq!(place.read()?, "#Island");
    Ok(())
}

/// The game loads nothing of a scene with such a one in it.
#[test]
fn a_scene_with_a_circle_of_its_own_comes_nowhere() -> Outcome {
    let (_place, app) = with(&[
        (
            "outer.bsn",
            ":\"one.bsn\" -- :\"tree.bsn\" -- :\"tree.bsn\"",
        ),
        ("one.bsn", "#One Children [ :\"two.bsn\" ]"),
        ("two.bsn", ":\"one.bsn\""),
        (
            "grove.bsn",
            ":\"tree.bsn\" -- :\"tree.bsn\" -- :\"gone.bsn\"",
        ),
        ("tree.bsn", "#Tree"),
    ])?;
    is_refused(add(&app, &scene(), "outer.bsn"), "assets/one.bsn");
    is_refused(add(&app, &scene(), "a.bsn"), "assets/a.bsn");
    // Twice the same one is no circle.
    add(&app, &scene(), "grove.bsn")?;
    Ok(())
}
