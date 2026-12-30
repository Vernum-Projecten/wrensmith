// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits over a real connection, as the app and an agent send them.

use wrensmith_link::app::AskError;
use wrensmith_link::message::{
    CopyThings, EditScene, GoToStep, ListSteps, ListThings, ReadThing, ReasonCode, Redo, Refusal,
    SceneAuthor, SceneChanges, SceneCommand, SceneEdit, Text, ThingHolder, ThingNumber, ThingPlace,
    Undo,
};

use crate::desk::{Desk, Outcome, Room, scene};

const TEXT: &str = "#House
bevy_ecs::hierarchy::Children [
    #Door village::Size(1)
    --
    #Window
]
--
#Sun bevy_transform::components::transform::Transform
";

const CHILDREN: &str = "bevy_ecs::hierarchy::Children";
const TRANSFORM: &str = "bevy_transform::components::transform::Transform";

/// Returns the things of a list with their names.
fn list(desk: &mut Desk, of: ThingHolder) -> Outcome<Vec<(ThingNumber, String)>> {
    let things = desk.ask(ListThings {
        scene: scene(),
        of,
        from: 0,
        most: 100,
    })?;
    let things = things.things.into_iter();
    let things = things.map(|info| {
        let name = info
            .name
            .map(wrensmith_link::message::SceneText::into_string);
        (info.thing, name.unwrap_or_default())
    });
    Ok(things.collect())
}

fn children(thing: ThingNumber) -> ThingHolder {
    ThingHolder::Thing {
        thing,
        relationship: CHILDREN.into(),
    }
}

/// Returns why an edit was refused.
fn refused<T: std::fmt::Debug>(answer: Result<T, AskError>) -> (u32, ReasonCode, Vec<String>) {
    match answer {
        Err(AskError::Refused(Refusal::EditRefused {
            edit,
            reason: Some(reason),
            problem,
            ..
        })) => {
            assert!(problem.as_str().ends_with('.'), "{}", problem.as_str());
            let values = reason.values.iter().map(|value| value.as_str().to_owned());
            (edit, reason.code, values.collect())
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_agent_edits_as_one_step_and_everybody_hears_of_it() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    let changes = desk.changes();
    let [(came, _)] = &changes[..] else {
        return Err(format!("{changes:?}").into());
    };
    assert_eq!(*came, SceneChanges::everything());
    let top = list(&mut desk, ThingHolder::Top)?;
    let [(house, _), (sun, _)] = top[..] else {
        return Err(format!("{top:?}").into());
    };
    let inside = list(&mut desk, children(house))?;
    let (door, _) = inside[0];
    let author = SceneAuthor::Agent {
        tool: Text::new("claude")?,
        task: Text::new("a garden")?,
    };
    let edited = desk.ask(EditScene {
        scene: scene(),
        command: SceneCommand {
            name: None,
            author: author.clone(),
            edits: vec![
                SceneEdit::Add {
                    place: ThingPlace::After(door),
                    things: "#Tree".into(),
                },
                SceneEdit::SetValue {
                    things: vec![sun],
                    part: TRANSFORM.into(),
                    // The file has neither of the two.
                    field: "translation.y".into(),
                    value: "9".into(),
                },
            ],
            gesture: None,
        },
    })?;
    let tree = edited.things[0];
    assert_eq!(edited.things, [tree, sun]);
    let names: Vec<String> = list(&mut desk, children(house))?
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    assert_eq!(names, ["Door", "Tree", "Window"]);
    let content = desk.ask(ReadThing {
        scene: scene(),
        thing: sun,
    })?;
    assert_eq!(content.holder, ThingHolder::Top);
    let part = content.parts[1].text.as_str();
    assert!(
        part.contains("translation: glam::Vec3 { x: 0.0, y: 9.0, z: 0.0 }"),
        "{part}"
    );
    let changes = desk.changes();
    let [(changes, state)] = &changes[..] else {
        return Err(format!("{changes:?}").into());
    };
    assert_eq!(changes.added, [tree]);
    assert_eq!(changes.parts[0].thing, sun);
    assert_eq!(state.undo, edited.step);
    let steps = desk.ask(ListSteps {
        scene: scene(),
        from: 0,
        most: 10,
    })?;
    assert_eq!((steps.all, steps.steps[0].things), (1, 2));
    assert_eq!(steps.steps[0].author, author);
    assert_eq!(steps.steps[0].name.as_str(), "several");

    let undone = desk.ask(Undo { scene: scene() })?;
    assert_eq!(undone.step, edited.step);
    assert_eq!(desk.text(), TEXT);
    let nothing = desk.ask(Undo { scene: scene() })?;
    assert_eq!(nothing.step, None);
    desk.ask(Redo { scene: scene() })?;
    assert!(desk.text().contains("#Tree"));
    let step = None;
    desk.ask(GoToStep {
        scene: scene(),
        step,
    })?;
    assert_eq!(desk.text(), TEXT);
    let step = edited.step;
    desk.ask(GoToStep {
        scene: scene(),
        step,
    })?;
    assert!(desk.text().contains("#Tree"));
    Ok(())
}

#[test]
fn what_was_copied_can_be_pasted() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    let house = list(&mut desk, ThingHolder::Top)?[0].0;
    let copied = desk.ask(CopyThings {
        scene: scene(),
        things: vec![house],
    })?;
    desk.edit(SceneEdit::Paste {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: copied.text,
    })?;
    let names: Vec<String> = list(&mut desk, ThingHolder::Top)?
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    assert_eq!(names, ["House", "Sun", "House2"]);
    Ok(())
}

#[test]
fn an_edit_that_does_not_work_has_a_reason_and_changes_nothing() -> Outcome {
    let room = Room::with(TEXT)?;
    let mut desk = room.start()?;
    let house = list(&mut desk, ThingHolder::Top)?[0].0;
    let door = list(&mut desk, children(house))?[0].0;
    let gone = ThingNumber(999);
    let number = door.0.to_string();
    let set = |field: &str, value: &str| SceneEdit::SetValue {
        things: vec![door],
        part: "village::Size".into(),
        field: field.into(),
        value: value.into(),
    };
    for (edit, code, values) in [
        (
            SceneEdit::Remove { things: vec![gone] },
            ReasonCode::ThingGone,
            vec!["999".to_owned()],
        ),
        (
            set("a b", "1"),
            ReasonCode::NoSuchValue,
            vec!["0".to_owned()],
        ),
        (set("x", "1"), ReasonCode::NoSuchValue, vec!["0".to_owned()]),
        // Nobody knows the type, so nobody knows what stands around the value.
        (
            set("2.x", "1"),
            ReasonCode::ValuesAroundUnknown,
            vec!["0".to_owned()],
        ),
        (set("0", "$"), ReasonCode::TextRefused, vec!["$".to_owned()]),
        (
            SceneEdit::AddPart {
                things: vec![door],
                part: "village::Size(3)".into(),
            },
            ReasonCode::PartIsThere,
            vec![number],
        ),
        (
            SceneEdit::Move {
                things: vec![house],
                place: ThingPlace::After(door),
            },
            ReasonCode::IntoItself,
            Vec::new(),
        ),
        (
            SceneEdit::Remove { things: Vec::new() },
            ReasonCode::NothingNamed,
            Vec::new(),
        ),
    ] {
        assert_eq!(refused(desk.edit(edit)), (0, code, values));
    }
    assert_eq!(desk.text(), TEXT);
    assert!(!desk.state()?.is_unsaved);
    let nobody = desk.ask(ReadThing {
        scene: scene(),
        thing: gone,
    });
    assert_eq!(nobody, Err(AskError::Refused(Refusal::NoSuchThing)));
    Ok(())
}

#[test]
fn long_lists_come_in_pieces() -> Outcome {
    let things: Vec<String> = (0..2500).map(|number| format!("#T{number}")).collect();
    let room = Room::with(&things.join("\n--\n"))?;
    let mut desk = room.start()?;
    let mut found = 0;
    loop {
        let some = desk.ask(ListThings {
            scene: scene(),
            of: ThingHolder::Top,
            from: found,
            most: u32::MAX,
        })?;
        assert_eq!(some.all, 2500);
        assert!(some.things.len() <= 1000);
        found += u32::try_from(some.things.len())?;
        if some.things.is_empty() {
            break;
        }
    }
    assert_eq!(found, 2500);
    Ok(())
}
