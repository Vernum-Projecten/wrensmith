// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drags in the view, with an engine that behaves and one that does not.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use wrensmith_link::message::{
    Dragged, EditScene, GoToStep, Input, InputNumber, ListSteps, LoadScene, Redo, Refusal,
    SaveScene, SceneAuthor, SceneCommand, SceneEdit, Text, ThingAt, ThingNumber, Undo,
};

use super::engine::{FakeEngine, Manner};
use super::{App, Outcome, Place, scene, wait};
use crate::{DeskError, News, Unsaved};

pub(super) const TEXT: &str = "#Door bevy_transform::components::transform::Transform
--
#Wall
";
pub(super) const DOOR: ThingNumber = ThingNumber(1);
pub(super) const WALL: ThingNumber = ThingNumber(2);

/// Puts things on a place of the X axis.
pub(super) fn at(things: &[ThingNumber], x: f32) -> Vec<ThingAt> {
    let places = things.iter().map(|thing| ThingAt {
        thing: *thing,
        translation: Some([x, 0.0, 0.0]),
        rotation: None,
        scale: None,
    });
    places.collect()
}

pub(super) struct Table {
    pub(super) app: App,
    pub(super) engine: FakeEngine,
    /// The last one to go, because the desk writes until its end.
    pub(super) place: Place,
    press: Cell<InputNumber>,
}

impl Table {
    pub(super) fn new() -> Outcome<Self> {
        Self::with(Manner::Good)
    }

    pub(super) fn with(manner: Manner) -> Outcome<Self> {
        Self::of(TEXT, manner)
    }

    fn of(text: &str, manner: Manner) -> Outcome<Self> {
        let place = Place::with(text)?;
        let app = place.start()?;
        let engine = FakeEngine::start(manner)?;
        app.project.draw_with(Some(Arc::clone(&engine.app)));
        engine.wait_for(Some(text))?;
        let press = Cell::default();
        Ok(Self {
            app,
            engine,
            place,
            press,
        })
    }

    pub(super) fn press(&self, with_copies: bool) -> InputNumber {
        let press = self.engine.app.input(Input::AllReleased {});
        self.app.project.drag_begins(press, with_copies);
        self.press.set(press);
        press
    }

    pub(super) fn says(&self, says: Dragged) {
        let press = self.press.get();
        self.engine.look(|copy| copy.says.push_back((press, says)));
    }

    /// Lets the engine say where the things are, and waits until the app knows it.
    pub(super) fn drags(&self, places: &[ThingAt]) -> Outcome {
        self.says(Dragged::To {
            places: places.to_vec(),
        });
        wait("the drag", || {
            Ok(self
                .app
                .news
                .dragged()
                .is_some_and(|view| view.places == places))
        })
    }

    /// Waits until the engine knows the copies.
    fn copies(&self) -> Outcome<Vec<ThingNumber>> {
        let copies = || {
            self.engine
                .look(|copy| copy.follows.last().and_then(|asked| asked.copies.clone()))
        };
        wait("the copies", || Ok(copies().is_some()))?;
        Ok(copies().ok_or("copies")?)
    }

    /// Waits until this drag is over for the engine. Returns the text that the view had then.
    pub(super) fn wait_for_end(&self, press: InputNumber) -> Outcome<String> {
        let ended = || {
            self.engine.look(|copy| {
                let mut ended = copy.ended.iter();
                ended
                    .find(|(number, _)| *number == press)
                    .map(|(_, text)| text.clone())
            })
        };
        wait("the end of the drag", || Ok(ended().is_some()))?;
        Ok(ended().ok_or("the end")?)
    }

    pub(super) fn steps(&self) -> Outcome<u32> {
        let steps = self.app.ask(ListSteps {
            scene: scene(),
            from: 0,
            most: 0,
        })?;
        Ok(steps.all)
    }

    pub(super) fn undo(&self) -> Outcome {
        self.app.ask(Undo { scene: scene() })?;
        Ok(())
    }
}

pub(super) fn is_at(text: &str, x: &str) -> bool {
    text.contains(&format!(
        "translation: glam::Vec3 {{ x: {x}, y: 0.0, z: 0.0 }}"
    ))
}

#[test]
fn a_drag_is_one_step_with_the_last_places() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    for x in [1.0, 2.0, 3.0] {
        table.drags(&at(&[DOOR, WALL], x))?;
    }
    assert_eq!(
        (table.app.text().as_str(), table.steps()?),
        (TEXT, 0),
        "not yet"
    );
    table.says(Dragged::LetGo {
        places: at(&[DOOR, WALL], 4.5),
    });
    let shown = table.wait_for_end(press)?;
    let text = table.app.text();
    assert_eq!(shown, text, "the edit comes before the end");
    assert_eq!(text.matches("x: 4.5").count(), 2, "{text}");
    assert_eq!(table.steps()?, 1);
    table.undo()?;
    assert_eq!(table.app.text(), TEXT);
    table.app.ask(Redo { scene: scene() })?;
    assert_eq!(table.app.text(), text);
    let over = std::iter::from_fn(|| table.app.news.now());
    assert_eq!(over.filter(|news| *news == News::DragOver).count(), 1);
    Ok(())
}

#[test]
fn a_press_that_is_no_drag_and_escape_change_nothing() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.says(Dragged::Nothing {});
    table.wait_for_end(press)?;
    let press = table.press(true);
    table.drags(&at(&[DOOR], 2.0))?;
    table.says(Dragged::Nothing {});
    table.wait_for_end(press)?;
    assert!(!table.app.state()?.is_unsaved);
    assert_eq!((table.app.text().as_str(), table.steps()?), (TEXT, 0));
    Ok(())
}

#[test]
fn a_drag_with_shift_moves_copies_in_the_same_step() -> Outcome {
    let table = Table::new()?;
    let press = table.press(true);
    table.says(Dragged::Copy { things: vec![DOOR] });
    let copies = table.copies()?;
    assert_eq!(copies.len(), 1);
    // The engine has them already, or it could not move them.
    assert_eq!(table.engine.text(), Some(table.app.text()));
    table.says(Dragged::LetGo {
        places: at(&copies, 7.0),
    });
    table.wait_for_end(press)?;
    let text = table.app.text();
    assert!(text.contains("#Door2") && is_at(&text, "7.0"), "{text}");
    assert_eq!(table.steps()?, 1);
    table.undo()?;
    assert_eq!(table.app.text(), TEXT);

    // Escape takes the copies along.
    let press = table.press(true);
    table.says(Dragged::Copy { things: vec![DOOR] });
    table.says(Dragged::Nothing {});
    table.wait_for_end(press)?;
    assert_eq!((table.app.text().as_str(), table.steps()?), (TEXT, 1));

    // An agent edits in the middle, and that stays.
    let press = table.press(true);
    table.says(Dragged::Copy { things: vec![DOOR] });
    wait("the copy", || Ok(table.app.text().contains("#Door2")))?;
    table.app.edit(SceneEdit::Rename {
        thing: WALL,
        name: Some("Fence".into()),
    })?;
    table.says(Dragged::Nothing {});
    table.wait_for_end(press)?;
    assert_eq!(table.app.text(), TEXT.replace("Wall", "Fence"));
    Ok(())
}

/// With copies, Escape takes a real step back.
#[test]
fn escape_leaves_undo_and_redo_as_they_were() -> Outcome {
    let table = Table::new()?;
    let name = Some("Fence".into());
    table.app.edit(SceneEdit::Rename { thing: WALL, name })?;
    let edited = table.app.text();
    table.undo()?;
    let before = table.app.state()?;
    assert!(before.undo.is_none() && before.redo.is_some());
    for with_copies in [false, true] {
        let press = table.press(with_copies);
        if with_copies {
            table.says(Dragged::Copy { things: vec![DOOR] });
            wait("the copy", || Ok(table.app.text().contains("#Door2")))?;
        } else {
            table.drags(&at(&[DOOR], 2.0))?;
        }
        table.says(Dragged::Nothing {});
        table.wait_for_end(press)?;
        let after = table.app.state()?;
        assert_eq!((after.undo, after.redo), (before.undo, before.redo));
        assert_eq!(table.app.text(), TEXT, "{with_copies}");
    }
    table.app.ask(Redo { scene: scene() })?;
    assert_eq!(table.app.text(), edited);
    Ok(())
}

#[test]
fn no_copies_come_without_shift_or_twice() -> Outcome {
    let table = Table::new()?;
    let copy = || Dragged::Copy { things: vec![DOOR] };
    let press = table.press(false);
    table.says(copy());
    table.wait_for_end(press)?;
    assert_eq!((table.app.text().as_str(), table.steps()?), (TEXT, 0));
    let press = table.press(true);
    table.says(copy());
    table.says(copy());
    table.wait_for_end(press)?;
    assert_eq!((table.app.text().as_str(), table.steps()?), (TEXT, 0));
    Ok(())
}

/// The code of the game runs there, so it can end at any moment.
#[test]
fn an_engine_that_ends_in_a_drag_keeps_its_newest_state() -> Outcome {
    let table = Table::new()?;
    table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    table.drags(&at(&[DOOR], 2.0))?;
    let Table {
        place, app, engine, ..
    } = table;
    engine.crash();
    wait("the edit", || Ok(app.text() != TEXT))?;
    let text = app.text();
    assert!(is_at(&text, "2.0"), "{text}");
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(&text))?;
    let table = Table {
        place,
        app,
        engine,
        press: Cell::default(),
    };
    assert_eq!(table.steps()?, 1);
    table.undo()?;
    assert_eq!(table.app.text(), TEXT);
    table.engine.wait_for(Some(TEXT))
}

#[test]
fn an_engine_that_hangs_in_a_drag_has_two_seconds() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 3.0))?;
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(table.app.text(), TEXT, "the mouse may rest");
    // The release of another press says nothing about this one.
    table.app.project.let_go(InputNumber::default());
    let released = Instant::now();
    table.app.project.let_go(press);
    table.wait_for_end(press)?;
    let took = released.elapsed();
    assert!(took >= Duration::from_millis(1900), "{took:?}");
    let text = table.app.text();
    assert!(is_at(&text, "3.0"), "{text}");
    // It wakes up and answers the old question.
    table.says(Dragged::LetGo {
        places: at(&[DOOR], 9.0),
    });
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!((table.app.text(), table.steps()?), (text, 1));
    Ok(())
}

/// Nobody was asked about an edit that is only in the view yet.
#[test]
fn a_drag_becomes_an_edit_before_its_scene_closes() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 3.0))?;
    let closed = table.app.project.close_scene(scene(), Unsaved::Keep).wait();
    let Err(crate::DeskError::UnsavedEdits(scenes)) = closed else {
        return Err(format!("{closed:?}").into());
    };
    assert_eq!(scenes.len(), 1);
    table.wait_for_end(press)?;
    assert!(is_at(&table.app.text(), "3.0"));

    table.press(false);
    table.drags(&at(&[DOOR], 4.0))?;
    table.app.ask(LoadScene { scene: scene() })?;
    assert!(is_at(&table.app.text(), "4.0"));

    table.press(false);
    table.drags(&at(&[DOOR], 5.0))?;
    table.app.desk.close().wait()?;
    let app = table.place.start()?;
    assert!(is_at(&app.text(), "5.0"), "the next start has it");
    Ok(())
}

/// The numbers come from another process.
#[test]
fn places_that_make_no_sense_are_left_out() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    let mut places = at(&[ThingNumber(999), DOOR, WALL], f32::NAN);
    places.extend(at(&[DOOR], 8.0));
    places[2].scale = Some([1.0, f32::INFINITY, 1.0]);
    places[2].rotation = Some([0.0, 0.0, 0.0, 1.0]);
    table.says(Dragged::LetGo { places });
    table.wait_for_end(press)?;
    let text = table.app.text();
    assert!(!text.contains("NaN") && !text.contains("inf"), "{text}");
    assert!(!text.contains("8.0"), "a second place of the same thing");
    assert!(text.contains("rotation: glam::Quat { x: 0.0"), "{text}");
    assert_eq!(table.steps()?, 1);
    Ok(())
}

/// Who works fast grabs the next thing before the engine told where the first one is.
#[test]
fn a_drag_is_not_lost_when_the_next_one_begins() -> Outcome {
    let table = Table::new()?;
    let first = table.press(false);
    table.app.project.let_go(first);
    let second = table.press(false);
    table.app.project.let_go(second);
    let third = table.press(true);
    for (press, thing, x) in [(first, DOOR, 4.5), (second, WALL, 5.5)] {
        let places = at(&[thing], x);
        table
            .engine
            .look(|copy| copy.says.push_back((press, Dragged::LetGo { places })));
        table.wait_for_end(press)?;
    }
    table.says(Dragged::Nothing {});
    table.wait_for_end(third)?;
    let text = table.app.text();
    assert!(is_at(&text, "4.5") && is_at(&text, "5.5"), "{text}");
    assert_eq!(table.steps()?, 2);
    Ok(())
}

/// Each of them could take two seconds, and the person waits.
#[test]
fn drags_that_wait_end_with_an_engine_that_hangs() -> Outcome {
    let table = Table::new()?;
    let first = table.press(false);
    table.drags(&at(&[DOOR], 3.0))?;
    let second = table.press(false);
    let begun = Instant::now();
    table.wait_for_end(first)?;
    table.wait_for_end(second)?;
    let took = begun.elapsed();
    assert!(took < Duration::from_millis(3500), "{took:?}");
    assert!(is_at(&table.app.text(), "3.0"));
    assert_eq!(table.steps()?, 1);
    Ok(())
}

fn rename(table: &Table, name: &str) -> Outcome {
    table.app.edit(SceneEdit::Rename {
        thing: WALL,
        name: Some(name.into()),
    })?;
    Ok(())
}

/// The engine says a moment after the release where the things are. The person does not wait for that.
#[test]
fn what_comes_after_the_release_comes_after_the_step_of_the_drag() -> Outcome {
    for asks in ["undo", "redo", "go to", "save"] {
        let table = Table::new()?;
        rename(&table, "Fence")?;
        rename(&table, "Gate")?;
        table.undo()?;
        let renamed = table.app.text();
        let press = table.press(false);
        table.drags(&at(&[DOOR], 1.0))?;
        table.app.project.let_go(press);
        let scene = scene();
        let asked = match asks {
            "undo" => table.app.begin(Undo { scene }),
            "redo" => table.app.begin(Redo { scene }),
            "go to" => table.app.begin(GoToStep { scene, step: None }),
            _ => {
                let saved = table.app.begin(SaveScene { scene });
                std::thread::sleep(Duration::from_millis(100));
                assert!(!saved.is_ready());
                let places = at(&[DOOR], 2.0);
                table.says(Dragged::LetGo { places });
                assert!(!saved.wait()?.is_unsaved);
                assert_eq!(table.place.read()?, table.app.text());
                assert!(is_at(&table.place.read()?, "2.0"));
                continue;
            }
        };
        std::thread::sleep(Duration::from_millis(100));
        assert!(!asked.is_ready(), "{asks} waits for the drag");
        table.says(Dragged::LetGo {
            places: at(&[DOOR], 2.0),
        });
        asked.wait()?;
        table.wait_for_end(press)?;
        let text = table.app.text();
        match asks {
            "undo" => assert_eq!(text, renamed),
            // The drag is a new step, so there is nothing to go on to.
            "redo" => assert!(is_at(&text, "2.0") && text.contains("#Fence"), "{text}"),
            _ => assert_eq!(text, TEXT),
        }
        assert_eq!(table.steps()?, 2, "{asks} loses no step");
    }
    Ok(())
}

/// The place has no names in this scene, so nobody can write it.
#[test]
fn a_drag_that_the_scene_does_not_take_says_so() -> Outcome {
    let text = "#Door bevy_transform::components::transform::Transform(1)\n";
    let table = Table::of(text, Manner::Good)?;
    for with_copies in [false, true] {
        let press = table.press(with_copies);
        let mut things = vec![DOOR];
        if with_copies {
            table.says(Dragged::Copy { things });
            things = table.copies()?;
        }
        table.says(Dragged::LetGo {
            places: at(&things, 2.0),
        });
        assert_eq!(table.wait_for_end(press)?, text, "{with_copies}");
        let news: Vec<News> = std::iter::from_fn(|| table.app.news.now()).collect();
        let told = news.iter().position(|news| {
            let refusal =
                |why: &DeskError| matches!(why, DeskError::Refused(Refusal::EditRefused { .. }));
            matches!(news, News::DragRefused(why) if refusal(why))
        });
        let over = news.iter().position(|news| *news == News::DragOver);
        assert!(told.is_some() && told < over, "{news:?}");
        assert_eq!(table.steps()?, 0);
    }
    Ok(())
}

/// The button is still down, so the drag ends where the things are.
#[test]
fn undo_in_a_drag_takes_that_drag_back() -> Outcome {
    let table = Table::new()?;
    rename(&table, "Fence")?;
    let renamed = table.app.text();
    let press = table.press(false);
    table.drags(&at(&[DOOR], 1.0))?;
    table.undo()?;
    table.wait_for_end(press)?;
    assert_eq!((table.app.text(), table.steps()?), (renamed, 2));
    table.app.ask(Redo { scene: scene() })?;
    assert!(is_at(&table.app.text(), "1.0"));
    Ok(())
}

/// Each question belongs to the moment when the person asked it.
#[test]
fn a_question_between_two_drags_comes_between_their_steps() -> Outcome {
    let table = Table::new()?;
    let first = table.press(false);
    table.app.project.let_go(first);
    let undone = table.app.begin(Undo { scene: scene() });
    let second = table.press(false);
    table.app.project.let_go(second);
    for (press, thing, x) in [(first, DOOR, 4.5), (second, WALL, 5.5)] {
        let places = at(&[thing], x);
        table
            .engine
            .look(|copy| copy.says.push_back((press, Dragged::LetGo { places })));
        table.wait_for_end(press)?;
    }
    undone.wait()?;
    let text = table.app.text();
    assert!(!is_at(&text, "4.5") && is_at(&text, "5.5"), "{text}");
    Ok(())
}

/// Both ask the same things, and there is one list for them (ADR 0020).
#[test]
fn a_person_and_an_agent_edit_in_turn() -> Outcome {
    let table = Table::new()?;
    let agent = table.app.project.for_agent();
    let mut texts = vec![table.app.text()];
    for round in 0..4_u8 {
        let press = table.press(false);
        table.drags(&at(&[DOOR], f32::from(round) + 0.25))?;
        // It comes in the middle of the drag, and the drag goes on.
        let edited = agent.ask(EditScene {
            scene: scene(),
            command: SceneCommand {
                name: None,
                author: SceneAuthor::Agent {
                    tool: Text::shortened("a tool"),
                    task: Text::shortened("a task"),
                },
                edits: vec![SceneEdit::Rename {
                    thing: WALL,
                    name: Some(format!("Wall{round}").into()),
                }],
                gesture: None,
            },
        });
        assert!(edited.wait()?.step.is_some());
        texts.push(table.app.text());
        table.says(Dragged::LetGo {
            places: at(&[DOOR], f32::from(round) + 0.5),
        });
        table.wait_for_end(press)?;
        texts.push(table.app.text());
    }
    assert_eq!(table.steps()?, 8);
    let last = texts.len() - 1;
    for text in texts[..last].iter().rev() {
        table.undo()?;
        assert_eq!(table.app.text(), *text);
    }
    for text in &texts[1..] {
        agent.ask(Redo { scene: scene() }).wait()?;
        assert_eq!(table.app.text(), *text);
    }
    table.engine.wait_for(texts.last().map(String::as_str))
}

#[test]
fn another_engine_ends_a_drag_where_it_is() -> Outcome {
    let table = Table::new()?;
    let press = table.press(false);
    table.drags(&at(&[DOOR], 3.0))?;
    let next = FakeEngine::start(Manner::Good)?;
    table.app.project.draw_with(Some(Arc::clone(&next.app)));
    assert!(is_at(&table.app.text(), "3.0"));
    assert_eq!(table.steps()?, 1);
    next.wait_for(Some(&table.app.text()))?;
    // The one before has nothing to say any more.
    table.app.project.let_go(press);
    table.says(Dragged::LetGo {
        places: at(&[DOOR], 9.0),
    });
    assert_eq!(table.steps()?, 1);
    assert!(is_at(&table.app.text(), "3.0"));
    Ok(())
}
