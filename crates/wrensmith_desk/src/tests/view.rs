// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! An engine draws a copy of the scene, and may end at any time.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    Event, ForgetScene, HandleSpace, LineUp, ListSteps, LoadScene, MoveThings, PathInProject,
    Position, ReasonCode, Redo, Refusal, SaveScene, SceneAuthor, SceneChanges, SceneEdit, Select,
    SelectHow, SelectWhat, Text, ThingMove, ThingNumber, Undo,
};
use wrensmith_scene::{Author, Broken, Command, CommandError, Edit};

use super::engine::{FakeEngine, Manner};
use super::{App, LONG, Outcome, Place, command, scene, wait};
use crate::questions::travel;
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
        Ok(std::iter::from_fn(|| app.news.now()).any(|news| matches!(news, News::InView { .. })))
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

/// A person adds something, and the app selects it as soon as the desk answers.
#[test]
fn the_engine_has_a_new_thing_before_the_answer_comes() -> Outcome {
    let place = Place::with(TEXT)?;
    let engine = FakeEngine::start(Manner::Good)?;
    let app = place.start()?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    for round in 0..20 {
        // The desk has more to do than this one, and the engine can still take all of it at once.
        let mut edits: Vec<_> = (0..8)
            .map(|_| {
                let edit = SceneEdit::Duplicate { things: vec![DOOR] };
                app.project.ask(command(scene(), vec![edit]))
            })
            .collect();
        let edited = edits.remove(0).wait()?;
        let select = Select {
            scene: scene(),
            what: SelectWhat::Things(edited.things.clone()),
            how: SelectHow::Only,
        };
        let selected = engine.app.ask(select, LONG).wait();
        let selected = selected.map(|it| it.things);
        assert_eq!(selected, Ok(edited.things), "{round}");
        for edit in edits {
            edit.wait()?;
        }
        engine.wait_for(Some(&app.text()))?;
    }
    Ok(())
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
        gesture: None,
    }
}

/// One thing without a place stops all of them, and the answer names it.
#[test]
fn nothing_is_lined_up_when_one_has_no_place() -> Outcome {
    let text = "#Door bevy_transform::components::transform::Transform\n--\n#Rules\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(text))?;
    let mut question = move_door();
    question.things.push(ThingNumber(2));
    question.by = ThingMove::LineUp(LineUp::Left);
    let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = app.ask(question) else {
        return Err("it has to refuse".into());
    };
    let reason = reason.ok_or("a reason")?;
    assert_eq!(reason.code, ReasonCode::ThingWithoutPlace);
    let names: Vec<_> = reason.values.iter().map(Text::as_str).collect();
    assert_eq!(names, ["Rules"]);
    assert_eq!(app.text(), text);
    Ok(())
}

#[test]
fn a_scene_that_is_in_line_already_stays_as_it_is() -> Outcome {
    let text = "#Door bevy_transform::components::transform::Transform\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(text))?;
    let mut question = move_door();
    question.by = ThingMove::LineUp(LineUp::EvenGaps);
    assert_eq!(app.ask(question)?.step, None);
    let steps = ListSteps {
        scene: scene(),
        from: 0,
        most: 1,
    };
    assert_eq!(app.ask(steps)?.all, 0);
    Ok(())
}

/// The places belong to the scene as it was, so the engine is asked once more.
#[test]
fn things_do_not_move_to_places_of_an_older_scene() -> Outcome {
    let text = "#Door bevy_transform::components::transform::Transform\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(text))?;
    let mut moved = None;
    while_it_is_busy(&engine, &app, || {
        moved = Some(app.begin(move_door()));
        // The engine has the question about the places, and it is about the scene of now.
        wait("the question", || {
            Ok(app.look(|room| room.questions.is_open()))
        })?;
        // As when the file changes, or a drag ends.
        app.look(|room| {
            let edit = Edit::Rename {
                thing: room
                    .scenes
                    .front()
                    .expect("a scene")
                    .scene
                    .document()
                    .all_things()[0],
                name: Some("Gate".to_owned()),
            };
            let command = Command::new(Author::Person, vec![edit]);
            let done = room.edit(&scene(), |opened| {
                Ok::<_, CommandError>(((), opened.scene.run(&command)?))
            });
            assert!(matches!(done, Some(Ok(()))));
        });
        Ok(())
    })?;
    moved.ok_or("a question")?.wait()?;
    assert!(app.text().contains("#Gate") && app.text().contains("x: 1.0"));
    assert_eq!(engine.look(|copy| copy.finds), 2);
    Ok(())
}

/// The graphics card or other programs can hold the engine up for seconds. No step of a person gets lost by that.
#[test]
fn things_still_move_when_the_engine_was_busy_for_a_while() -> Outcome {
    let text = "#Door bevy_transform::components::transform::Transform\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(text))?;
    let mut asked = None;
    while_it_is_busy(&engine, &app, || {
        asked = Some((
            app.begin(move_door()),
            app.begin(SaveScene { scene: scene() }),
        ));
        std::thread::sleep(Duration::from_secs(3));
        Ok(())
    })?;
    let (moved, saved) = asked.ok_or("two questions")?;
    moved.wait()?;
    saved.wait()?;
    assert!(place.read()?.contains("x: 1.0"));
    Ok(())
}

/// A single number of a scale needs its neighbours, and only the engine knows them.
#[test]
fn a_value_still_changes_when_the_engine_was_busy_for_a_while() -> Outcome {
    let text = "#Door bevy_transform::components::transform::Transform\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(text))?;
    let mut changed = None;
    while_it_is_busy(&engine, &app, || {
        changed = Some(app.begin(command(scene(), vec![place_at("scale.x", "4.0")])));
        std::thread::sleep(Duration::from_secs(3));
        Ok(())
    })?;
    changed.ok_or("a question")?.wait()?;
    assert!(app.text().contains("x: 4.0"));
    Ok(())
}

/// The app gives its last work three seconds.
#[test]
fn the_end_does_not_wait_long_for_an_engine_that_hangs() -> Outcome {
    let place = Place::with("#Door bevy_transform::components::transform::Transform\n")?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Hangs)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    // Several steps of a key that stays down, and a save.
    let moved: Vec<_> = (0..4).map(|_| app.begin(move_door())).collect();
    let changed = app.begin(command(scene(), vec![place_at("scale.x", "4.0")]));
    let saved = app.begin(SaveScene { scene: scene() });
    wait("the question", || {
        Ok(app.look(|room| room.questions.is_open()))
    })?;
    let begun = std::time::Instant::now();
    app.desk.close().wait()?;
    for moved in moved {
        assert!(moved.wait().is_err());
    }
    assert!(changed.wait().is_err());
    saved.wait()?;
    assert!(
        begun.elapsed() < Duration::from_secs(3),
        "{:?}",
        begun.elapsed()
    );
    Ok(())
}

#[test]
fn things_move_together_as_the_engine_says() -> Outcome {
    let text = "#Door bevy_transform::components::transform::Transform\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let is_refused = |answer, why: ReasonCode| {
        let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = answer else {
            panic!("{answer:?}");
        };
        assert_eq!(reason.map(|reason| reason.code), Some(why));
    };
    let has_to_run = |answer| is_refused(answer, ReasonCode::ViewHasToRun);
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
    // The first one waits as long as it can, and the others with it. So a save behind them has its turn.
    let begun = std::time::Instant::now();
    let moved: Vec<_> = (0..4).map(|_| app.begin(move_door())).collect();
    let saved = app.begin(SaveScene { scene: scene() });
    for moved in moved {
        is_refused(moved.wait(), ReasonCode::ViewTooBusy);
    }
    saved.wait()?;
    assert!(
        begun.elapsed() < Duration::from_secs(15),
        "{:?}",
        begun.elapsed()
    );
    // A later one waits for the engine again.
    let _moved = app.begin(move_door());
    wait("the question", || {
        Ok(app.look(|room| room.questions.is_open()))
    })?;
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
    assert_eq!(code, Some(ReasonCode::ViewTooBusy));
    second?;
    assert_eq!(app.project.refused_edits(), 1);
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
        let news = std::iter::from_fn(|| app.news.now());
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

/// Many pieces are on their way, and the engine refuses each of them.
#[test]
fn a_refused_scene_of_many_pieces_is_told_once() -> Outcome {
    let thing = format!("#Thing Text(\"{}\")\n--\n", "a".repeat(2000));
    let place = Place::with(&(thing.repeat(7000) + "#Last\n"))?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Refuses)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    wait("a few answers", || Ok(engine.look(|copy| copy.asked) > 1))?;
    std::thread::sleep(Duration::from_millis(300));
    let _is_open = app.state()?;
    let news = std::iter::from_fn(|| app.news.now());
    let told = news.filter(|news| matches!(news, News::NotInView { .. }));
    assert_eq!(told.count(), 1);
    Ok(())
}

/// The change behind it is on its way already, and the engine says that its copy is too old for that one.
#[test]
fn the_view_is_right_again_after_a_change_that_failed() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    // The engine answers nothing before both are on their way.
    engine.look(|copy| {
        copy.skips = 1;
        duplicate(&app)?;
        duplicate(&app)
    })?;
    engine.wait_for(Some(&app.text()))?;
    assert_eq!(engine.look(|copy| copy.whole), 2);
    Ok(())
}

/// The change behind the one that failed still waits in the desk.
#[test]
fn the_view_is_right_again_when_the_next_change_did_not_go_yet() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    engine.look(|copy| copy.skips = 1);
    duplicate(&app)?;
    engine.wait_for(Some(&app.text()))
}

/// The app can ask an engine too much at once, and then a piece of the scene does not arrive.
#[test]
fn a_scene_that_did_not_arrive_goes_again() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    engine.look(|copy| copy.loses = 2);
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    assert_eq!(engine.look(|copy| copy.loses), 0);
    // One that arrived counts anew, so a long day has no last try.
    for _ in 0..2 {
        engine.look(|copy| copy.loses = 5);
        let whole = engine.look(|copy| copy.whole);
        app.look(|room| room.view.show_again(&scene()));
        wait("the scene", || {
            Ok(engine.look(|copy| copy.whole) == whole + 1)
        })?;
    }
    // It does not go on without an end.
    let engine = FakeEngine::start(Manner::Good)?;
    engine.look(|copy| copy.loses = usize::MAX);
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    wait("the news", || {
        let mut news = std::iter::from_fn(|| app.news.now());
        Ok(news.any(|news| matches!(news, News::NotInView { .. })))
    })
}

/// The person can open another scene before the engine says no.
#[test]
fn a_refused_scene_is_named_also_when_another_one_is_in_front() -> Outcome {
    let place = Place::with(TEXT)?;
    let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
    std::fs::write(place.file().with_file_name("b.bsn"), "#B\n")?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Refuses)?;
    let front = other.clone();
    // The desk hears the answer after the other scene came.
    let shown = Arc::clone(&engine.app);
    let number = app.look(|room| room.project_number()).ok_or("a project")?;
    app.look(move |room| {
        room.draw_with(number, Some(shown));
        room.work();
        std::thread::sleep(Duration::from_millis(300));
        room.view.show(&front);
        room.work();
    });
    let told = std::cell::RefCell::new(Vec::new());
    wait("the news", || {
        let news = std::iter::from_fn(|| app.news.now());
        told.borrow_mut()
            .extend(news.filter(|news| matches!(news, News::NotInView { .. })));
        Ok(told.borrow().len() >= 2)
    })?;
    // A fast engine refuses the second one before the desk told about the first.
    let refused = |scene| News::NotInView {
        scene,
        error: AskError::Refused(Refusal::NotUnderstood),
    };
    assert_eq!(*told.borrow(), [refused(scene()), refused(other)]);
    Ok(())
}

/// No list of steps should ever do this, so the broken step comes from the test.
#[test]
fn a_scene_goes_again_when_the_list_of_undo_is_broken() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    let whole = engine.look(|copy| copy.whole);
    while app.news.now().is_some() {}
    let refused = app.look(|room| travel(room, &scene(), |_| Err(Broken)));
    let Err(Refusal::EditRefused { reason, .. }) = refused else {
        return Err(format!("{refused:?}").into());
    };
    let lost = Some(ReasonCode::UndoLost);
    assert_eq!(reason.map(|reason| reason.code), lost);
    wait("the whole scene", || {
        Ok(engine.look(|copy| copy.whole) == whole + 1)
    })?;
    let news: Vec<News> = std::iter::from_fn(|| app.news.now()).collect();
    let everything = SceneChanges::everything();
    let is_told = |news: &News| matches!(news, News::Event(Event::SceneChanged { changes, .. }) if *changes == everything);
    assert!(news.iter().any(is_told), "{news:?}");
    let is_lost = |news: &News| matches!(news, News::Event(Event::Problem { reason: Some(reason), .. }) if Some(reason.code) == lost);
    assert!(news.iter().any(is_lost), "{news:?}");
    Ok(())
}

/// Holds the engine up until `work` is done, so that nothing is answered in between.
fn while_it_is_busy(engine: &FakeEngine, app: &App, work: impl FnOnce() -> Outcome) -> Outcome {
    // The answer to the scene can still be on its way, and would make room in the middle of the work.
    let scene = PathInProject::try_from("assets/none.bsn".to_owned())?;
    engine.app.ask(ForgetScene { scene }, LONG).wait()?;
    engine.look(|_| {
        work()?;
        // The view has its turn behind the last answer, and this comes behind that.
        app.look(|_| ());
        app.look(|_| ());
        Ok(())
    })
}

#[test]
fn a_change_that_the_engine_has_no_room_for_brings_the_whole_scene() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
    let mut held = Vec::new();
    while_it_is_busy(&engine, &app, || {
        for _ in 0..wrensmith_link::app::MOST_QUESTIONS {
            let scene = other.clone();
            held.push(engine.app.ask(ForgetScene { scene }, LONG));
        }
        duplicate(&app)?;
        // Many tries go by before there is room.
        std::thread::sleep(Duration::from_millis(800));
        Ok(())
    })?;
    engine.wait_for(Some(&app.text()))?;
    assert_eq!(engine.look(|copy| copy.whole), 2);
    let mut news = std::iter::from_fn(|| app.news.now());
    assert!(!news.any(|news| matches!(news, News::NotInView { .. })));
    Ok(())
}

#[test]
fn a_change_that_is_too_large_brings_the_whole_scene() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    // The scene is as large as one may be, and a message has the same limit for all of it.
    let label = "a".repeat((8 << 20) - 50);
    let text = format!("#Door Text(\"{label}\")\n--\n#Wall Text(\"{label}\")\n");
    place.write(&text)?;
    engine.wait_for(Some(&text))?;
    assert_eq!(engine.look(|copy| copy.whole), 2);
    Ok(())
}

#[test]
fn an_engine_that_is_far_behind_gets_the_whole_scene() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    while_it_is_busy(&engine, &app, || (0..200).try_for_each(|_| duplicate(&app)))?;
    engine.wait_for(Some(&app.text()))?;
    assert_eq!(engine.look(|copy| copy.whole), 2);
    Ok(())
}

#[test]
fn an_engine_for_an_older_project_gets_no_scene() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let opening = app.desk.open_project(place.project()?, Unsaved::Keep);
    let (project, _news) = opening.wait()?;
    project.ask(LoadScene { scene: scene() }).wait()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    assert!(app.look(|room| room.view.engine().is_none()));
    project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))
}

/// An app that is busy for a while does not get each change, and hears that everything may be different.
#[test]
fn news_that_nobody_reads_become_one_about_everything() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    for _ in 0..200 {
        duplicate(&app)?;
    }
    let mut changes = app.changes();
    loop {
        // The rest comes when there is room for it.
        let more = app.changes();
        if more.is_empty() {
            break;
        }
        changes.extend(more);
    }
    assert!(changes.len() < 140, "{}", changes.len());
    let everything = SceneChanges::everything();
    let all = changes
        .iter()
        .skip(1)
        .rposition(|(what, _)| *what == everything);
    let after = changes.len() - 1 - all.ok_or("the news about everything")?;
    assert!(after <= 65, "{after} came one by one after it");
    let last = changes.last().ok_or("news")?;
    assert_eq!(last.1, app.state()?);
    Ok(())
}

/// Nothing rings when there is room again, and nobody edits either.
#[test]
fn a_scene_that_has_no_room_goes_again_by_itself() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
    let mut held = Vec::new();
    while_it_is_busy(&engine, &app, || {
        for _ in 0..wrensmith_link::app::MOST_QUESTIONS {
            let scene = other.clone();
            held.push(engine.app.ask(ForgetScene { scene }, LONG));
        }
        app.ask(LoadScene { scene: scene() })?;
        // The view has its turn behind the answer.
        app.look(|_| ());
        let rest = app.look(|room| room.rest());
        assert!(rest <= Duration::from_millis(100), "{rest:?}");
        Ok(())
    })?;
    wait("the scene once more", || {
        Ok(engine.look(|copy| copy.whole) == 2)
    })
}
