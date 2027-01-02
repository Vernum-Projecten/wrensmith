// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! No scene comes into itself, whatever is saved and whoever asks.

use std::cell::RefCell;
use std::fs;

use wrensmith_link::message::{
    CopyThings, Event, GoToStep, LoadScene, PathInProject, ReasonCode, Redo, Refusal, SaveScene,
    SceneEdit, SceneEdited, ThingHolder, ThingNumber, ThingPlace, Undo,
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

/// Waits until the app heard of a circle in this scene, and returns the values of its reason.
fn circle(app: &App, scene: &PathInProject) -> Outcome<Vec<String>> {
    let found = RefCell::new(None);
    super::wait("the circle", || {
        for event in app.heard() {
            if let Event::Problem {
                scene: Some(of),
                reason: Some(reason),
                ..
            } = event
                && reason.code == ReasonCode::ScenesInCircle
                && of == *scene
            {
                let values = reason.values.iter().map(|value| value.as_str().to_owned());
                *found.borrow_mut() = Some(values.collect());
            }
        }
        Ok(found.borrow().is_some())
    })?;
    Ok(found.into_inner().ok_or("a circle")?)
}

fn wait_for_the_end(app: &App, scene: &PathInProject) -> Outcome {
    let gone = Event::ProblemGone {
        scene: Some(scene.clone()),
        reason: ReasonCode::ScenesInCircle,
    };
    super::wait("the end of the circle", || Ok(app.heard().contains(&gone)))
}

/// Each scene is taken back to an earlier state of its own, and nobody refuses that.
#[test]
fn an_undo_that_puts_two_scenes_into_each_other_is_told() -> Outcome {
    let (_place, app) = with(&[("town.bsn", "#Town :\"a.bsn\"")])?;
    let town = named("town.bsn")?;
    let of_town = || town.clone();
    app.ask(LoadScene { scene: of_town() })?;
    let part = SceneEdit::RemovePart {
        things: vec![ThingNumber(1)],
        part: ":\"a.bsn\"".into(),
    };
    app.ask(command(of_town(), vec![part]))?;
    let new = add(&app, &scene(), "town.bsn")?.things[0];
    let expected = ["assets/a.bsn", "assets/town.bsn", ":\"a.bsn\"", "1"];
    app.ask(Undo { scene: of_town() })?;
    assert_eq!(circle(&app, &town)?, expected);
    app.ask(Redo { scene: of_town() })?;
    wait_for_the_end(&app, &town)?;
    app.ask(GoToStep {
        scene: of_town(),
        step: None,
    })?;
    let told = circle(&app, &scene())?;
    assert_eq!(
        told[..3],
        ["assets/town.bsn", "assets/a.bsn", ":\"town.bsn\""]
    );
    assert_eq!(told[3..], [new.0.to_string()]);

    // What was told is enough to take it out, and that is one step.
    app.ask(command(
        scene(),
        vec![SceneEdit::RemovePart {
            things: vec![ThingNumber(told[3].parse()?)],
            part: told[2].as_str().into(),
        }],
    ))?;
    wait_for_the_end(&app, &scene())
}

/// Nobody edited anything. The circle can lie further inside, and a path can go back with `..`.
#[test]
fn a_circle_in_files_written_by_hand_is_told_when_the_scene_opens() -> Outcome {
    let (_place, app) = with(&[
        (
            "outer.bsn",
            "#Outer :\"tree.bsn\" -- :\"one.bsn\" -- :\"one.bsn\"",
        ),
        ("one.bsn", ":\"two.bsn\""),
        ("two.bsn", ":\"levels/../one.bsn\""),
        ("tree.bsn", "#Tree"),
        ("self.bsn", "#Self :\"self.bsn\""),
    ])?;
    let outer = ["assets/two.bsn", "assets/one.bsn", ":\"one.bsn\"", "2", "3"];
    let two = [
        "assets/one.bsn",
        "assets/two.bsn",
        ":\"levels/../one.bsn\"",
        "1",
    ];
    let own = ["assets/self.bsn", "assets/self.bsn", ":\"self.bsn\"", "1"];
    for (name, expected) in [
        ("outer.bsn", &outer[..]),
        ("two.bsn", &two),
        ("self.bsn", &own),
    ] {
        let scene = named(name)?;
        // A tab that opens once more forgot what it heard.
        for _ in 0..2 {
            let scene = scene.clone();
            app.ask(LoadScene { scene })?;
            assert_eq!(circle(&app, &named(name)?)?, expected, "{name}");
        }
    }
    Ok(())
}
