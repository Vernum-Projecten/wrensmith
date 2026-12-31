// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Who has their turn when, around the drags of the person.

use std::fs;
use std::time::{Duration, Instant};

use wrensmith_link::message::{
    AnswerFileChange, Dragged, FileAnswer, ForgetScene, InputNumber, ListSteps, LoadScene,
    LookAtScene, PathInProject, Redo, SaveScene, SceneEdit, SceneFile, ThingHolder, ThingPlace,
    Undo,
};

use super::drags::{DOOR, TEXT, Table, WALL, at, is_at};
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

/// Lets the engine say where the things of this press are at its end.
fn ends_at(table: &Table, press: InputNumber, x: f32) {
    let places = at(&[DOOR], x);
    table
        .engine
        .look(|copy| copy.says.push_back((press, Dragged::LetGo { places })));
}

#[test]
fn a_question_behind_a_click_is_answered_when_the_click_is_over() -> Outcome {
    let table = Table::new()?;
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

/// The desk was busy, so the answer about the end and the question come in one round.
#[test]
fn a_question_takes_the_newest_places_that_are_here() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    let ends = std::sync::Arc::new(std::sync::Barrier::new(2));
    let begins = std::sync::Arc::clone(&ends);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            table.app.look(move |_| {
                begins.wait();
                std::thread::sleep(Duration::from_millis(500));
            });
        });
        ends.wait();
        ends_at(&table, press, 2.0);
        table.app.begin(SaveScene { scene: scene() })
    })
    .wait()?;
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
