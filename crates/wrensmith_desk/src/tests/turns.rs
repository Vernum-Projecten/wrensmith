// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Who has their turn when, around the drags of the person.

use std::fs;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use wrensmith_link::message::{
    AnswerFileChange, Dragged, FileAnswer, ForgetScene, GoToStep, InputNumber, ListSteps,
    LoadScene, LookAtScene, PathInProject, Redo, SaveScene, SceneEdit, SceneFile, ThingHolder,
    ThingPlace, Undo,
};

use super::drags::{DOOR, TEXT, Table, WALL, at, is_at};
use super::engine::{FakeEngine, Manner};
use super::{Outcome, command, scene, wait};
use crate::{DeskError, News, Unsaved};

/// Much less than the desk rests when nothing rings.
const SOON: Duration = Duration::from_secs(10);

fn rename(name: &str) -> SceneEdit {
    SceneEdit::Rename {
        thing: WALL,
        name: Some(name.into()),
    }
}

/// The first looks at the file of the scene ring too, a moment after it opened.
fn let_it_rest() {
    std::thread::sleep(Duration::from_millis(1200));
}

/// Lets the engine say where the things of this press are at its end.
fn ends_at(table: &Table, press: InputNumber, x: f32) {
    let places = at(&[DOOR], x);
    table
        .engine
        .look(|copy| copy.says.push_back((press, Dragged::LetGo { places })));
}

#[test]
fn a_question_behind_a_click_is_answered_when_the_click_is_over() -> Outcome {
    // This engine does not even say that it heard of the end.
    let table = Table::with(Manner::Hangs)?;
    let press = table.press(false);
    table.app.project.let_go(press);
    let asked = table.app.begin(LookAtScene { scene: scene() });
    std::thread::sleep(Duration::from_millis(100));
    assert!(!asked.is_ready(), "it can still be a drag");
    let begun = Instant::now();
    table.says(Dragged::Nothing {});
    assert!(!asked.wait()?.is_unsaved);
    assert!(begun.elapsed() < SOON, "{:?}", begun.elapsed());
    Ok(())
}

/// The person saves and closes the app at once, and an agent asked something in between.
#[test]
fn what_was_asked_before_closing_is_done() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 3.0))?;
    table.app.project.let_go(press);
    let saved = table.app.begin(SaveScene { scene: scene() });
    let agent = table.app.project.for_agent();
    let edited = agent.ask(command(scene(), vec![rename("Fence")]));
    let closing = table.app.desk.close();
    std::thread::sleep(Duration::from_millis(100));
    assert!(!saved.is_ready() && !edited.is_ready());
    assert_eq!(closing.left(), [], "the drag is no edit yet");
    ends_at(&table, press, 4.5);
    saved.wait()?;
    edited.wait()?;
    assert_eq!(closing.wait()?, []);
    let text = table.place.read()?;
    assert!(is_at(&text, "4.5") && text.contains("#Wall"), "{text}");
    let next = table.place.start()?.text();
    assert!(is_at(&next, "4.5") && next.contains("#Fence"), "{next}");
    Ok(())
}

#[test]
fn what_an_agent_puts_into_a_copy_stays_after_escape() -> Outcome {
    let table = Table::new()?;
    let press = table.press(true);
    table.says(Dragged::Copy {
        things: vec![DOOR, WALL],
    });
    wait("the copies", || Ok(table.app.text().contains("#Wall2")))?;
    let asked = || {
        table
            .engine
            .look(|copy| copy.follows.iter().find_map(|asked| asked.copies.clone()))
    };
    wait("the question about them", || Ok(asked().is_some()))?;
    let copies = asked().unwrap_or_default();
    let into = ThingHolder::Thing {
        thing: copies[0],
        relationship: "Children".into(),
    };
    let add = SceneEdit::Add {
        place: ThingPlace::LastIn(into),
        things: "#Lamp".into(),
    };
    let agent = table.app.project.for_agent();
    agent.ask(command(scene(), vec![add])).wait()?;
    table.says(Dragged::Nothing {});
    table.wait_for_end(press)?;
    let text = table.app.text();
    assert!(text.contains("#Lamp") && text.contains("#Door2"), "{text}");
    assert!(!text.contains("#Wall2"), "{text}");
    for _ in 0..table.steps()? {
        table.undo()?;
    }
    assert_eq!(table.app.text(), TEXT);
    Ok(())
}

/// Each of these would write the half drag, or take it back.
#[test]
fn an_agent_waits_until_the_person_lets_go() -> Outcome {
    for asks in ["save", "undo", "load"] {
        let table = Table::new()?;
        table.app.edit(rename("Fence"))?;
        let before = table.app.text();
        let agent = table.app.project.for_agent();
        let press = table.press(false);
        table.drags(&at(&[DOOR], 1.0))?;
        let scene = scene();
        let (mut saved, mut undone, mut loaded) = (None, None, None);
        match asks {
            "save" => saved = Some(agent.ask(SaveScene { scene })),
            "undo" => undone = Some(agent.ask(Undo { scene })),
            _ => loaded = Some(agent.ask(LoadScene { scene })),
        }
        // The later questions of the agent stay behind that one, and nobody else waits.
        let later = agent.ask(LookAtScene {
            scene: super::scene(),
        });
        let other = table.app.project.for_agent();
        other
            .ask(LookAtScene {
                scene: super::scene(),
            })
            .wait()?;
        assert_eq!(table.app.text(), before);
        assert!(!later.is_ready());
        assert_eq!(table.place.read()?, TEXT);
        table.app.project.let_go(press);
        ends_at(&table, press, 2.0);
        table.wait_for_end(press)?;
        if let Some(saved) = saved {
            assert!(!saved.wait()?.is_unsaved);
            assert!(is_at(&table.place.read()?, "2.0"), "the whole drag");
        }
        if let Some(undone) = undone {
            undone.wait()?;
            assert_eq!(table.app.text(), before, "the whole drag is one step");
        }
        if let Some(loaded) = loaded {
            loaded.wait()?;
        }
        later.wait()?;
        assert_eq!(table.steps()?, 2);
    }
    Ok(())
}

#[test]
fn an_agent_hears_after_two_seconds_that_the_person_still_moves_something() -> Outcome {
    let table = Table::new()?;
    let agent = table.app.project.for_agent();
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    let begun = Instant::now();
    let saved = agent.ask(SaveScene { scene: scene() });
    let redone = table.app.project.for_agent().ask(Redo { scene: scene() });
    assert_eq!(saved.wait(), Err(DeskError::PersonIsMoving));
    let took = begun.elapsed();
    assert!(
        (Duration::from_millis(1900)..SOON).contains(&took),
        "{took:?}"
    );
    assert_eq!(redone.wait(), Err(DeskError::PersonIsMoving));
    // What does not touch the drag has its turn at any time.
    let steps = agent.ask(ListSteps {
        scene: scene(),
        from: 0,
        most: 0,
    });
    assert_eq!(steps.wait()?.all, 0);
    // The drag goes on, and Escape leaves nothing of it.
    table.drags(&at(&[DOOR], 2.0))?;
    table.says(Dragged::Nothing {});
    table.wait_for_end(press)?;
    assert_eq!(
        (table.app.text(), table.place.read()?),
        (TEXT.to_owned(), TEXT.to_owned())
    );
    agent.ask(SaveScene { scene: scene() }).wait()?;
    Ok(())
}

/// All of them wait at the same time, and the app does not wait for them when it closes.
#[test]
fn many_questions_of_an_agent_take_no_longer_than_one() -> Outcome {
    for closes in [false, true] {
        let table = Table::new()?;
        let agent = table.app.project.for_agent();
        table.press(false);
        table.drags(&at(&[DOOR], 1.0))?;
        let begun = Instant::now();
        let saves: Vec<_> = (0..300)
            .map(|_| agent.ask(SaveScene { scene: scene() }))
            .collect();
        // The person has a place in the row all the time.
        assert!(!table.app.state()?.is_unsaved);
        if closes {
            table.app.desk.close().wait()?;
            assert!(
                begun.elapsed() < Duration::from_secs(1),
                "{:?}",
                begun.elapsed()
            );
        }
        let answers = saves.into_iter().map(|save| save.wait().map(drop));
        let (moving, full): (Vec<_>, Vec<_>) =
            answers.partition(|answer| *answer == Err(DeskError::PersonIsMoving));
        assert!(
            full.iter().all(|answer| *answer == Err(DeskError::TooMany)),
            "{full:?}"
        );
        assert!(moving.len() >= 192 && !full.is_empty(), "{}", moving.len());
        assert!(
            begun.elapsed() < Duration::from_secs(4),
            "{:?}",
            begun.elapsed()
        );
        assert_eq!(table.place.read()?, TEXT);
    }
    Ok(())
}

/// An agent that gave up holds no place in the row.
#[test]
fn a_question_that_nobody_waits_for_goes_at_once() -> Outcome {
    let table = Table::new()?;
    let agent = table.app.project.for_agent();
    table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    drop(agent.ask(SaveScene { scene: scene() }));
    let begun = Instant::now();
    agent.ask(LookAtScene { scene: scene() }).wait()?;
    assert!(
        begun.elapsed() < Duration::from_secs(1),
        "{:?}",
        begun.elapsed()
    );
    Ok(())
}

#[test]
fn an_agent_saves_another_scene_during_a_drag() -> Outcome {
    let table = Table::new()?;
    let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
    let file = table.place.file().with_file_name("b.bsn");
    fs::write(&file, "#Wall\n--\n#Tree\n")?;
    table.app.ask(LoadScene {
        scene: other.clone(),
    })?;
    table.app.ask(LoadScene { scene: scene() })?;
    let agent = table.app.project.for_agent();
    table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    agent
        .ask(command(other.clone(), vec![rename("Bush")]))
        .wait()?;
    agent.ask(SaveScene { scene: other }).wait()?;
    assert!(fs::read_to_string(&file)?.contains("#Bush"));
    assert_eq!(table.steps()?, 0, "the drag goes on");
    Ok(())
}

/// Does something while the desk is busy, so all of it comes to the desk at once.
fn while_busy<T>(table: &Table, work: impl FnOnce() -> T) -> T {
    let busy = Arc::new(Barrier::new(2));
    let is_busy = Arc::clone(&busy);
    std::thread::scope(|scope| {
        let app = &table.app;
        scope.spawn(|| {
            app.look(move |_| {
                is_busy.wait();
                std::thread::sleep(Duration::from_millis(500));
            });
        });
        busy.wait();
        work()
    })
}

/// The desk was busy, so the answer about the end and the question come in one round.
#[test]
fn a_question_takes_the_newest_places_that_are_here() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    let saved = while_busy(&table, || {
        ends_at(&table, press, 2.0);
        table.app.begin(SaveScene { scene: scene() })
    });
    saved.wait()?;
    assert!(is_at(&table.place.read()?, "2.0"));
    Ok(())
}

/// The next press came before the engine told the end of the first one.
#[test]
fn a_drag_that_waits_in_the_row_can_be_let_go_and_has_an_end() -> Outcome {
    let table = Table::new()?;
    let first = table.press(false);
    let second = table.press(false);
    table.app.project.let_go(second);
    let undone = table.app.begin(Undo { scene: scene() });
    ends_at(&table, first, 1.0);
    table.wait_for_end(first)?;
    std::thread::sleep(Duration::from_millis(100));
    assert!(!undone.is_ready(), "it is about the second one");
    ends_at(&table, second, 2.0);
    undone.wait()?;
    let text = table.app.text();
    assert!(is_at(&text, "1.0"), "{text}");

    // Here the engine never says anything about the second one.
    let first = table.press(false);
    let second = table.press(false);
    table.app.project.let_go(second);
    ends_at(&table, first, 3.0);
    table.wait_for_end(first)?;
    let begun = Instant::now();
    table.app.state()?;
    let took = begun.elapsed();
    assert!(
        (Duration::from_millis(1500)..SOON).contains(&took),
        "{took:?}"
    );
    Ok(())
}

/// The press came after the question to close, and that waits for a save.
#[test]
fn a_drag_goes_with_its_project() -> Outcome {
    let table = Table::new()?;
    table.app.edit(rename("Fence"))?;
    table
        .app
        .look(|room| room.disk.rest(Duration::from_millis(500)));
    let saved = table.app.begin(SaveScene { scene: scene() });
    let closed = table.app.project.close(Unsaved::Keep);
    table.press(false);
    table.press(false);
    saved.wait()?;
    closed.wait()?;
    let left = table
        .app
        .look(|room| (room.drag.is_some(), room.next_drags.len()));
    assert_eq!(left, (false, 0));
    Ok(())
}

#[test]
fn an_answer_about_the_file_ends_a_drag() -> Outcome {
    let table = Table::new()?;
    table.app.edit(rename("Fence"))?;
    table.place.write(TEXT.replace("Door", "Gate"))?;
    table
        .app
        .wait("the question", |state| state.file == SceneFile::Changed)?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    table.app.ask(AnswerFileChange {
        scene: scene(),
        answer: FileAnswer::KeepScene,
        seen: None,
    })?;
    table.wait_for_end(press)?;
    let text = table.app.text();
    assert!(is_at(&text, "1.0") && text.contains("#Fence"), "{text}");
    Ok(())
}

/// The picture has the things aside until the engine hears of the end.
#[test]
fn the_end_of_a_drag_arrives_when_the_engine_has_room() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
    let mut held = Vec::new();
    table.engine.look(|copy| {
        for _ in 0..wrensmith_link::app::MOST_QUESTIONS {
            let scene = other.clone();
            held.push(table.engine.app.ask(ForgetScene { scene }, SOON));
        }
        copy.says.push_back((press, Dragged::Nothing {}));
        // The person takes it back, and that ends the drag.
        table.app.ask(Undo { scene: scene() })?;
        std::thread::sleep(Duration::from_millis(500));
        Ok::<_, DeskError>(())
    })?;
    table.wait_for_end(press)?;
    wait("the news", || {
        let mut news = std::iter::from_fn(|| table.app.news.now());
        Ok(news.any(|news| news == News::DragOver))
    })
}

/// Another agent and the window can ask at the same time, so each kind of question is tried.
#[test]
fn agents_wait_while_the_person_is_asked_about_unsaved_edits() -> Outcome {
    let table = Table::new()?;
    table.app.edit(rename("Fence"))?;
    let edited = table.app.text();
    let decides = table.app.project.person_decides();
    let closed = table.app.project.close(Unsaved::Keep).wait();
    assert!(
        matches!(closed, Err(DeskError::UnsavedEdits(_))),
        "{closed:?}"
    );
    let agents: Vec<_> = (0..4).map(|_| table.app.project.for_agent()).collect();
    let saved = agents[0].ask(SaveScene { scene: scene() });
    let renamed = agents[1].ask(command(scene(), vec![rename("Gate")]));
    let undone = agents[2].ask(Undo { scene: scene() });
    // Looking changes nothing.
    agents[3].ask(LookAtScene { scene: scene() }).wait()?;
    assert_eq!(saved.wait().map(drop), Err(DeskError::PersonIsAsked));
    assert_eq!(renamed.wait().map(drop), Err(DeskError::PersonIsAsked));
    assert_eq!(undone.wait().map(drop), Err(DeskError::PersonIsAsked));
    assert_eq!(
        (table.app.text(), table.place.read()?),
        (edited, TEXT.to_owned())
    );
    // The person goes on with the work, or the window is gone.
    let saved = agents[0].ask(SaveScene { scene: scene() });
    std::thread::sleep(Duration::from_millis(100));
    assert!(!saved.is_ready());
    let begun = Instant::now();
    drop(decides);
    saved.wait()?;
    assert!(
        begun.elapsed() < Duration::from_secs(1),
        "{:?}",
        begun.elapsed()
    );
    assert!(table.place.read()?.contains("#Fence"));
    Ok(())
}

/// Nothing is unsaved here, so the desk has no other reason to look again soon.
#[test]
fn an_agent_goes_on_as_soon_as_the_person_decided() -> Outcome {
    let table = Table::new()?;
    let_it_rest();
    let decides = table.app.project.person_decides();
    let agent = table.app.project.for_agent();
    let edited = agent.ask(command(scene(), vec![rename("Fence")]));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!edited.is_ready());
    let begun = Instant::now();
    drop(decides);
    edited.wait()?;
    assert!(
        begun.elapsed() < Duration::from_secs(1),
        "{:?}",
        begun.elapsed()
    );
    Ok(())
}

/// "Do not save" keeps its meaning, also for a drag that the question ended.
#[test]
fn what_the_person_throws_away_is_in_no_file() -> Outcome {
    let table = Table::new()?;
    let agent = table.app.project.for_agent();
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    let saved = agent.ask(SaveScene { scene: scene() });
    let decides = table.app.project.person_decides();
    let Err(DeskError::UnsavedEdits(unsaved)) = table.app.project.close(Unsaved::Keep).wait()
    else {
        panic!("the drag is an edit now");
    };
    table.wait_for_end(press)?;
    assert_eq!(table.steps()?, 1);
    assert!(!saved.is_ready());
    table
        .app
        .project
        .close(Unsaved::ThrowAway(unsaved))
        .wait()?;
    drop(decides);
    assert_eq!(saved.wait().map(drop), Err(DeskError::OtherProject));
    assert_eq!(table.place.read()?, TEXT);
    Ok(())
}

/// The answer about the project is known, so nobody waits for it.
#[test]
fn an_agent_of_the_project_before_hears_at_once_that_it_is_closed() -> Outcome {
    let table = Table::new()?;
    let agent = table.app.project.for_agent();
    let folder = table.place.project()?;
    let (project, _news) = table.app.desk.open_project(folder, Unsaved::Keep).wait()?;
    let _decides = project.person_decides();
    let begun = Instant::now();
    let saved = agent.ask(SaveScene { scene: scene() }).wait();
    assert_eq!(saved.map(drop), Err(DeskError::OtherProject));
    assert!(
        begun.elapsed() < Duration::from_secs(1),
        "{:?}",
        begun.elapsed()
    );
    Ok(())
}

/// The first of two questions still waits for the disk or for the engine.
#[test]
fn closing_waits_for_the_question_that_is_open() -> Outcome {
    let table = Table::new()?;
    let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
    fs::write(table.place.file().with_file_name("b.bsn"), "#Tree\n")?;
    let loaded = table.app.begin(LoadScene {
        scene: other.clone(),
    });
    let looked = table.app.begin(LookAtScene { scene: other });
    table.app.desk.close().wait()?;
    loaded.wait()?;
    looked.wait()?;

    let table = Table::new()?;
    let value = SceneEdit::SetValue {
        things: vec![DOOR],
        part: "bevy_transform::components::transform::Transform".into(),
        field: "translation.x".into(),
        value: "2.0".into(),
    };
    let edited = table.engine.look(|_| {
        let edited = table.app.begin(command(scene(), vec![value]));
        wait("the question", || {
            Ok(table.app.look(|room| room.questions.is_open()))
        })?;
        let closing = table.app.desk.close();
        std::thread::sleep(Duration::from_millis(100));
        assert!(!edited.is_ready());
        Ok::<_, Box<dyn std::error::Error>>((edited, closing))
    });
    let (edited, closing) = edited?;
    edited.wait()?;
    closing.wait()?;
    let text = table.place.start()?.text();
    assert!(text.contains("x: 2.0"), "{text}");
    Ok(())
}

/// The person let go and pressed again, and the engine only tells the end of the first one.
#[test]
fn an_agent_waits_for_the_second_of_two_drags_too() -> Outcome {
    let table = Table::new()?;
    let agent = table.app.project.for_agent();
    let first = table.press(false);
    table.app.project.let_go(first);
    let second = table.press(false);
    let saved = agent.ask(SaveScene { scene: scene() });
    ends_at(&table, first, 1.0);
    table.wait_for_end(first)?;
    table.drags(&at(&[DOOR], 2.0))?;
    assert!(!saved.is_ready());
    assert_eq!(table.place.read()?, TEXT);
    ends_at(&table, second, 3.0);
    table.app.project.let_go(second);
    saved.wait()?;
    assert!(is_at(&table.place.read()?, "3.0"));
    Ok(())
}

#[test]
fn going_to_a_step_ends_a_drag() -> Outcome {
    let table = Table::new()?;
    table.app.edit(rename("Fence"))?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    table.app.ask(GoToStep {
        scene: scene(),
        step: None,
    })?;
    table.wait_for_end(press)?;
    assert_eq!(table.app.text(), TEXT);
    assert_eq!(
        table.steps()?,
        2,
        "the drag is a step, and all of them can come again"
    );
    Ok(())
}

/// The save came before the press, and the desk was busy with something else.
#[test]
fn a_question_before_a_press_does_not_end_that_drag() -> Outcome {
    let table = Table::new()?;
    table.app.edit(rename("Fence"))?;
    let saved = while_busy(&table, || {
        let saved = table.app.begin(SaveScene { scene: scene() });
        table.press(false);
        saved
    });
    saved.wait()?;
    table.drags(&at(&[DOOR], 1.0))?;
    assert_eq!(table.steps()?, 1, "the drag goes on");
    Ok(())
}

/// The next engine gets the scene as it is, and knows nothing of an older press.
#[test]
fn an_engine_hears_only_of_its_own_drags() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    let next = FakeEngine::start(Manner::Good)?;
    // The end of the drag finds no room, so it is still here when the next engine comes.
    let mut held = Vec::new();
    table.engine.look(|_| {
        let other = PathInProject::try_from("assets/b.bsn".to_owned())?;
        for _ in 0..wrensmith_link::app::MOST_QUESTIONS {
            let scene = other.clone();
            held.push(table.engine.app.ask(ForgetScene { scene }, SOON));
        }
        table.app.ask(Undo { scene: scene() })?;
        table.app.project.draw_with(Some(Arc::clone(&next.app)));
        next.wait_for(Some(TEXT))
    })?;
    table.app.edit(rename("Fence"))?;
    next.wait_for(Some(&table.app.text()))?;
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(next.look(|copy| copy.ended.clone()), []);
    assert!(
        table
            .engine
            .look(|copy| copy.ended.iter().all(|(of, _)| *of != press))
    );
    Ok(())
}

/// The engine never says that it heard of the end, and nothing else rings.
#[test]
fn an_agent_goes_on_as_soon_as_escape_ends_the_drag() -> Outcome {
    let table = Table::with(Manner::Hangs)?;
    let_it_rest();
    let agent = table.app.project.for_agent();
    table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    let saved = agent.ask(SaveScene { scene: scene() });
    std::thread::sleep(Duration::from_millis(100));
    assert!(!saved.is_ready());
    let begun = Instant::now();
    table.says(Dragged::Nothing {});
    saved.wait()?;
    assert!(
        begun.elapsed() < Duration::from_secs(1),
        "{:?}",
        begun.elapsed()
    );
    assert_eq!(table.place.read()?, TEXT);
    Ok(())
}

/// Nobody asked anything, and the engine says the last places a moment later.
#[test]
fn closing_waits_for_the_last_places_of_a_drag() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 3.0))?;
    table.app.project.let_go(press);
    let closing = table.app.desk.close();
    std::thread::sleep(Duration::from_millis(100));
    ends_at(&table, press, 4.5);
    closing.wait()?;
    assert!(is_at(&table.place.start()?.text(), "4.5"));
    Ok(())
}

/// Before a question about unsaved work, the last edit comes into its scene, also while the button is still down.
#[test]
fn what_the_person_still_drags_is_an_edit_when_they_close() -> Outcome {
    let table = Table::new()?;
    table.press(false);
    table.drags(&at(&[DOOR], 3.0))?;
    assert_eq!(table.app.project.unsaved().wait()?, []);
    table.app.project.finish_edits().wait()?;
    assert_eq!(table.app.project.unsaved().wait()?.len(), 1);
    assert!(is_at(&table.app.text(), "3.0"));
    Ok(())
}
