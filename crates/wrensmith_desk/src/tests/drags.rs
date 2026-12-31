// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drags in the view, with an engine that behaves and one that does not.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use wrensmith_link::message::{
    Dragged, Input, InputNumber, ListSteps, LoadScene, Redo, SceneEdit, ThingAt, ThingNumber, Undo,
};

use super::engine::{FakeEngine, Manner};
use super::{App, Outcome, Place, scene, wait};
use crate::{News, Unsaved};

const TEXT: &str = "#Door bevy_transform::components::transform::Transform
--
#Wall
";
const DOOR: ThingNumber = ThingNumber(1);
const WALL: ThingNumber = ThingNumber(2);

/// Puts things on a place of the X axis.
fn at(things: &[ThingNumber], x: f32) -> Vec<ThingAt> {
    let places = things.iter().map(|thing| ThingAt {
        thing: *thing,
        translation: Some([x, 0.0, 0.0]),
        rotation: None,
        scale: None,
    });
    places.collect()
}

struct Table {
    place: Place,
    app: App,
    engine: FakeEngine,
    press: Cell<InputNumber>,
}

impl Table {
    fn new() -> Outcome<Self> {
        let place = Place::with(TEXT)?;
        let app = place.start()?;
        let engine = FakeEngine::start(Manner::Good)?;
        app.project.draw_with(Some(Arc::clone(&engine.app)));
        engine.wait_for(Some(TEXT))?;
        let press = Cell::default();
        Ok(Self {
            place,
            app,
            engine,
            press,
        })
    }

    fn press(&self, with_copies: bool) -> InputNumber {
        let press = self.engine.app.input(Input::AllReleased {});
        self.app.project.drag_begins(press, with_copies);
        self.press.set(press);
        press
    }

    fn says(&self, says: Dragged) {
        let press = self.press.get();
        self.engine.look(|copy| copy.says.push_back((press, says)));
    }

    /// Lets the engine say where the things are, and waits until the app knows it.
    fn drags(&self, places: &[ThingAt]) -> Outcome {
        self.says(Dragged::To {
            places: places.to_vec(),
        });
        wait("the drag", || {
            Ok(self
                .app
                .project
                .dragged()
                .is_some_and(|view| view.places == places))
        })
    }

    /// Waits until this drag is over for the engine. Returns the text that the view had then.
    fn wait_for_end(&self, press: InputNumber) -> Outcome<String> {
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

    fn steps(&self) -> Outcome<u32> {
        let steps = self.app.ask(ListSteps {
            scene: scene(),
            from: 0,
            most: 0,
        })?;
        Ok(steps.all)
    }

    fn undo(&self) -> Outcome {
        self.app.ask(Undo { scene: scene() })?;
        Ok(())
    }
}

fn is_at(text: &str, x: &str) -> bool {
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
    let over = std::iter::from_fn(|| table.app.project.news());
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
    wait("the copies", || {
        Ok(table
            .engine
            .look(|copy| copy.follows.iter().any(|asked| asked.copies.is_some())))
    })?;
    let copies = table
        .engine
        .look(|copy| copy.follows.last().and_then(|asked| asked.copies.clone()));
    let copies = copies.ok_or("copies")?;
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
    table.app.desk.close();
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
    assert!(text.contains("rotation: glam::Quat { x: 0.0"), "{text}");
    assert_eq!(table.steps()?, 1);
    Ok(())
}
