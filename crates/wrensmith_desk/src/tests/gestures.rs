// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A value that is dragged in the inspector, and Escape.

use wrensmith_link::message::{
    EditScene, Redo, SaveScene, SceneAuthor, SceneCommand, SceneEdit, Text, ThingNumber, Undo,
};

use super::{App, Outcome, Place, scene};

const TEXT: &str = "#Door\nvillage::Size(1)\n";
const GESTURE: u64 = 7;

fn size(app: &App, value: u8, author: SceneAuthor, gesture: Option<u64>) -> Outcome {
    app.ask(EditScene {
        scene: scene(),
        command: SceneCommand {
            name: None,
            author,
            edits: vec![SceneEdit::SetValue {
                things: vec![ThingNumber(1)],
                part: "village::Size".into(),
                field: "0".into(),
                value: value.to_string().into(),
            }],
            gesture,
        },
    })?;
    Ok(())
}

fn person(app: &App, value: u8, gesture: Option<u64>) -> Outcome {
    size(app, value, SceneAuthor::Person, gesture)
}

fn agent() -> SceneAuthor {
    SceneAuthor::Agent {
        tool: Text::shortened("a tool"),
        task: Text::shortened("a task"),
    }
}

fn call_off(app: &App) -> Outcome<bool> {
    Ok(app.project.call_off(scene(), GESTURE).wait()?)
}

fn has(app: &App, size: u8) -> bool {
    app.text() == TEXT.replace('1', &size.to_string())
}

#[test]
fn a_drag_that_is_called_off_leaves_no_trace() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    person(&app, 2, None)?;
    app.ask(Undo { scene: scene() })?;
    let before = app.state()?;
    for value in 3..9 {
        person(&app, value, Some(GESTURE))?;
    }
    assert!(has(&app, 8));
    assert!(call_off(&app)?);
    let after = app.state()?;
    assert!(has(&app, 1) && !after.is_unsaved, "{after:?}");
    assert_eq!((after.undo, after.redo), (before.undo, before.redo));
    assert!(!call_off(&app)?, "there is nothing any more");
    app.ask(Redo { scene: scene() })?;
    assert!(has(&app, 2), "what could be done again still can");
    Ok(())
}

/// The field then brings the old value back itself.
#[test]
fn a_drag_that_is_over_cannot_be_called_off() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    person(&app, 2, Some(GESTURE))?;
    app.ask(SaveScene { scene: scene() })?;
    assert!(!call_off(&app)?, "it was saved");
    person(&app, 3, Some(GESTURE))?;
    size(&app, 4, agent(), None)?;
    assert!(!call_off(&app)?, "an agent edited since");
    size(&app, 5, agent(), Some(GESTURE))?;
    assert!(!call_off(&app)?, "the agent has the same number");
    assert!(has(&app, 5));
    Ok(())
}
