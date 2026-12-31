// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An engine draws a copy of the scene, and may end at any time.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    HandleSpace, ListSteps, LoadScene, MoveThings, PathInProject, Position, ReasonCode, Redo,
    Refusal, SceneAuthor, SceneEdit, ThingMove, ThingNumber, Undo,
};

use super::engine::{FakeEngine, Manner};
use super::{App, Outcome, Place, command, scene, wait};
use crate::{DeskError, News, Unsaved};

const TEXT: &str = "#Door // of oak\nTransform\n--\n#Wall Transform\n";
const DOOR: ThingNumber = ThingNumber(1);

fn duplicate(app: &App) -> Outcome {
    let things = vec![DOOR];
    app.edit(SceneEdit::Duplicate { things })?;
    Ok(())
}

/// Sets a value inside one that the file leaves out.
fn place_at(field: &str, value: &str) -> SceneEdit {
    SceneEdit::SetValue {
        things: vec![DOOR],
        part: "Transform".into(),
        field: field.into(),
        value: value.into(),
    }
}

fn steps(app: &App) -> Outcome<u32> {
    let steps = app.ask(ListSteps {
        scene: scene(),
        from: 0,
        most: 0,
    })?;
    Ok(steps.all)
}

#[test]
fn the_engine_follows_each_edit() -> Outcome {
    let place = Place::with(TEXT)?;
    let engine = FakeEngine::start(Manner::Good)?;
    let app = place.start()?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    wait("the news", || {
        Ok(std::iter::from_fn(|| app.project.news())
            .any(|news| matches!(news, News::InView { .. })))
    })?;
    for _ in 0..100 {
        duplicate(&app)?;
    }
    engine.wait_for(Some(&app.text()))?;
    for _ in 0..30 {
        app.ask(Undo { scene: scene() })?;
    }
    app.ask(Redo { scene: scene() })?;
    engine.wait_for(Some(&app.text()))?;
    place.write("#Other\n")?;
    engine.wait_for(Some(&app.text()))?;
    app.throw_away()?;
    engine.wait_for(None)
}

/// The engine runs the code of the game, so it can end in the middle of everything.
#[test]
fn an_engine_that_ends_takes_nothing_with_it() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    for round in 1..=5 {
        let engine = FakeEngine::start(Manner::Good)?;
        app.project.draw_with(Some(Arc::clone(&engine.app)));
        if round % 2 == 0 {
            engine.wait_for(Some(&app.text()))?;
        }
        duplicate(&app)?;
        engine.crash();
        duplicate(&app)?;
        assert_eq!(steps(&app)?, round * 2);
    }
    let now = app.text();
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(&now))?;
    for _ in 0..10 {
        app.ask(Undo { scene: scene() })?;
    }
    assert_eq!(app.text(), TEXT);
    engine.wait_for(Some(TEXT))?;
    app.project.draw_with(None);
    duplicate(&app)?;
    Ok(())
}

#[test]
fn an_engine_with_another_version_gets_the_whole_scene() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    engine.look(|copy| {
        if let Some((_, version, _)) = &mut copy.shown {
            *version += 1000;
        }
    });
    duplicate(&app)?;
    duplicate(&app)?;
    engine.wait_for(Some(&app.text()))?;
    assert_eq!(engine.look(|copy| copy.whole), 2);
    Ok(())
}

#[test]
fn the_scene_in_front_is_in_the_view() -> Outcome {
    let place = Place::with(TEXT)?;
    let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
    fs::write(place.file().with_file_name("b.bsn"), "#Other\n")?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    let load = |scene: &PathInProject| LoadScene {
        scene: scene.clone(),
    };
    app.ask(load(&other))?;
    engine.wait_for(Some("#Other\n"))?;
    // An edit of a scene behind it does not reach the view, and is there when it comes back.
    duplicate(&app)?;
    app.ask(load(&scene()))?;
    engine.wait_for(Some(&app.text()))?;
    // One behind it closes, and the engine forgets its camera and its selection.
    app.project
        .close_scene(other.clone(), Unsaved::Keep)
        .wait()?;
    wait("the end of a scene", || {
        Ok(engine.look(|copy| copy.forgotten == [other.clone()]))
    })?;
    assert_eq!(engine.text(), Some(app.text()));
    Ok(())
}

/// Moves the door by one unit, as an agent or a menu does.
fn move_door() -> MoveThings {
    MoveThings {
        scene: scene(),
        things: vec![DOOR],
        by: ThingMove::Move(Position::new(1.0, 0.0, 0.0).expect("a way")),
        space: HandleSpace::World,
        author: SceneAuthor::Person,
    }
}

#[test]
fn things_move_together_as_the_engine_says() -> Outcome {
    let text = "#Door bevy_transform::components::transform::Transform\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let has_to_run = |answer| {
        let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = answer else {
            panic!("{answer:?}");
        };
        let code = reason.map(|reason| reason.code);
        assert_eq!(code, Some(ReasonCode::ViewHasToRun));
    };
    has_to_run(app.ask(move_door()));
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    // It comes with the edits before it, which the engine has to know first.
    let things = vec![DOOR];
    let (first, second) = app.ask_both(
        command(scene(), vec![SceneEdit::Duplicate { things }]),
        move_door(),
    );
    first?;
    assert_eq!(second?.things, [DOOR]);
    let moved = app.text();
    assert_eq!(moved.matches("x: 1.0, y: 0.0").count(), 1, "{moved}");
    assert_eq!(steps(&app)?, 2);
    engine.wait_for(Some(&moved))?;
    engine.look(|copy| copy.is_old = 1);
    app.ask(move_door())?;
    engine.look(|copy| copy.is_old = 9);
    has_to_run(app.ask(move_door()));
    let mut elsewhere = move_door();
    elsewhere.scene = PathInProject::try_from("assets/b.bsn".to_owned())?;
    let answer = app.ask(elsewhere);
    assert_eq!(answer, Err(DeskError::Refused(Refusal::SceneNotOpen)));

    let engine = FakeEngine::start(Manner::Hangs)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    has_to_run(app.ask(move_door()));
    app.ask(Undo { scene: scene() })?;
    Ok(())
}

#[test]
fn the_engine_completes_what_the_file_leaves_out() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let refused = |app: &App, code: ReasonCode| {
        let answer = app.edit(place_at("translation.x", "2.0"));
        let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = answer else {
            panic!("{answer:?}");
        };
        assert_eq!(reason.map(|reason| reason.code), Some(code));
        assert_eq!(app.text(), TEXT);
    };
    refused(&app, ReasonCode::ViewHasToRun);
    let engine = FakeEngine::start(Manner::KnowsNothing)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    refused(&app, ReasonCode::ValuesAroundUnknown);

    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    // The second edit stands on the first, and the third asks for something else.
    let edits = vec![
        place_at("translation.x", "2.0"),
        place_at("translation.y", "3.0"),
        place_at("scale.x", "4.0"),
    ];
    let edited = app.ask(command(scene(), edits))?;
    assert!(edited.step.is_some());
    let text = app.text();
    assert!(text.contains("x: 2.0, y: 3.0, z: 0.0"), "{text}");
    assert!(text.contains("x: 4.0, y: 0.0"), "{text}");
    assert_eq!(steps(&app)?, 1);
    engine.wait_for(Some(&text))?;
    app.ask(Undo { scene: scene() })?;
    assert_eq!(app.text(), TEXT);
    Ok(())
}

/// Commands stay in their order, so the ones behind it wait, and not for long.
#[test]
fn an_engine_that_hangs_holds_up_a_command_for_a_moment_only() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Hangs)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let start = std::time::Instant::now();
    let things = vec![DOOR];
    let (first, second) = app.ask_both(
        command(scene(), vec![place_at("translation.x", "2.0")]),
        command(scene(), vec![SceneEdit::Duplicate { things }]),
    );
    let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = first else {
        return Err(format!("{first:?}").into());
    };
    let code = reason.map(|reason| reason.code);
    assert_eq!(code, Some(ReasonCode::ViewHasToRun));
    second?;
    assert!(start.elapsed() < Duration::from_secs(30));
    Ok(())
}

/// The pieces of a large scene are more than an engine takes at once, and edits go on meanwhile.
#[test]
fn a_large_scene_reaches_the_engine_with_the_edits_behind_it() -> Outcome {
    let thing = format!("#Thing Text(\"{}\")\n--\n", "a".repeat(2000));
    let place = Place::with(&(thing.repeat(7000) + "#Last\n"))?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    for _ in 0..5 {
        duplicate(&app)?;
    }
    engine.wait_for(Some(&app.text()))?;
    assert_eq!(engine.look(|copy| copy.whole), 1);
    Ok(())
}

/// It is told once, and the scene is not sent for ever.
#[test]
fn an_engine_that_does_not_take_the_scene_is_told() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Refuses)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let told = std::cell::RefCell::new(Vec::new());
    wait("the news", || {
        let news = std::iter::from_fn(|| app.project.news());
        let news = news.filter(|news| !matches!(news, News::Event(_)));
        told.borrow_mut().extend(news);
        Ok(!told.borrow().is_empty())
    })?;
    std::thread::sleep(Duration::from_millis(300));
    let error = AskError::Refused(Refusal::NotUnderstood);
    let scene = scene();
    assert_eq!(*told.borrow(), [News::NotInView { scene, error }]);
    assert_eq!(engine.look(|copy| copy.asked), 1);
    duplicate(&app)?;
    Ok(())
}
