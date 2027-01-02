// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits as the app and an agent send them.

use std::sync::Arc;

use wrensmith_link::message::{
    CopyThings, EditScene, GoToStep, GroupThings, HandleSpace, ListChange, ListSteps, ListThings,
    MoveThings, PlaceThings, Position, ReadThing, ReadTree, Reason, ReasonCode, Redo, Refusal,
    SceneAuthor, SceneChanges, SceneCommand, SceneEdit, SceneEdited, Text, ThingHolder, ThingMove,
    ThingNumber, ThingPlace, Undo, UngroupThings,
};

use super::engine::{FakeEngine, Manner};
use super::{App, Outcome, Place, command, scene};
use crate::read::parse;
use crate::{DeskError, ReadsLists};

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
fn list(app: &App, of: ThingHolder) -> Outcome<Vec<(ThingNumber, String)>> {
    let things = app.ask(ListThings {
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
fn refused<T: std::fmt::Debug>(answer: Result<T, DeskError>) -> (u32, ReasonCode, Vec<String>) {
    match answer {
        Err(DeskError::Refused(Refusal::EditRefused {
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
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let changes = app.changes();
    let [(came, _)] = &changes[..] else {
        return Err(format!("{changes:?}").into());
    };
    assert_eq!(*came, SceneChanges::everything());
    let top = list(&app, ThingHolder::Top)?;
    let [(house, _), (sun, _)] = top[..] else {
        return Err(format!("{top:?}").into());
    };
    let inside = list(&app, children(house))?;
    let (door, _) = inside[0];
    let author = SceneAuthor::Agent {
        tool: Text::new("claude")?,
        task: Text::new("a garden")?,
    };
    let edited = app.ask(EditScene {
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
                    // The file has neither of the two, so the engine is asked. This one puts every
                    // value at `x`.
                    field: "translation.y".into(),
                    value: "9".into(),
                },
            ],
            gesture: None,
        },
    })?;
    let tree = edited.things[0];
    assert_eq!(edited.things, [tree, sun]);
    let names: Vec<String> = list(&app, children(house))?
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    assert_eq!(names, ["Door", "Tree", "Window"]);
    let content = app.ask(ReadThing {
        scene: scene(),
        thing: sun,
    })?;
    assert_eq!(content.holder, ThingHolder::Top);
    let part = content.parts[1].text.as_str();
    assert!(
        part.contains("translation: Vec3 { x: 9, y: 0.0, z: 0.0 }"),
        "{part}"
    );
    let changes = app.changes();
    let [(changes, state)] = &changes[..] else {
        return Err(format!("{changes:?}").into());
    };
    assert_eq!(changes.added, [tree]);
    assert_eq!(changes.parts[0].thing, sun);
    assert_eq!(state.undo, edited.step);
    let steps = app.ask(ListSteps {
        scene: scene(),
        from: 0,
        most: 10,
    })?;
    assert_eq!((steps.all, steps.steps[0].things), (1, 2));
    assert_eq!(steps.steps[0].author, author);
    assert_eq!(steps.steps[0].name.as_str(), "several");

    let undone = app.ask(Undo { scene: scene() })?;
    assert_eq!(undone.step, edited.step);
    assert_eq!(app.text(), TEXT);
    let nothing = app.ask(Undo { scene: scene() })?;
    assert_eq!(nothing.step, None);
    app.ask(Redo { scene: scene() })?;
    assert!(app.text().contains("#Tree"));
    let step = None;
    app.ask(GoToStep {
        scene: scene(),
        step,
    })?;
    assert_eq!(app.text(), TEXT);
    let step = edited.step;
    app.ask(GoToStep {
        scene: scene(),
        step,
    })?;
    assert!(app.text().contains("#Tree"));
    Ok(())
}

/// Every kind of edit that there is, with the things of [`TEXT`].
fn all_edits(house: ThingNumber, door: ThingNumber, sun: ThingNumber) -> Vec<SceneEdit> {
    let size = || "village::Size".into();
    vec![
        SceneEdit::Add {
            place: ThingPlace::After(door),
            things: "#Tree".into(),
        },
        SceneEdit::Paste {
            place: ThingPlace::LastIn(ThingHolder::Top),
            things: "#Gate village::Size(2)".into(),
        },
        SceneEdit::Remove {
            things: vec![house],
        },
        SceneEdit::Duplicate {
            things: vec![house, sun],
        },
        SceneEdit::Rename {
            thing: door,
            name: Some("Gate".into()),
        },
        SceneEdit::Move {
            things: vec![sun],
            place: ThingPlace::Before(house),
        },
        SceneEdit::SetValue {
            things: vec![door],
            part: size(),
            field: "0".into(),
            value: "7".into(),
        },
        SceneEdit::ResetValue {
            things: vec![door],
            part: size(),
            field: "0".into(),
        },
        SceneEdit::AddPart {
            things: vec![door, sun],
            part: "village::Colour(3)".into(),
        },
        SceneEdit::RemovePart {
            things: vec![door],
            part: size(),
        },
        SceneEdit::ReplacePart {
            things: vec![door],
            part: size(),
            new: "village::Width(4)".into(),
        },
    ]
}

/// Whoever did it, and whoever takes it back, every byte of the scene is as it was.
#[test]
fn every_edit_of_a_person_and_an_agent_can_be_undone_and_done_again() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    engine.wait_for(Some(TEXT))?;
    let all = app.ask(ReadTree { scene: scene() })?;
    let [house, door, sun] = [0, 1, 3].map(|at| all[at].info.thing);
    let person = (app.project.clone(), SceneAuthor::Person);
    let agent = SceneAuthor::Agent {
        tool: Text::new("claude")?,
        task: Text::new("a garden")?,
    };
    let agent = (app.project.for_agent(), agent);
    let check = |what: &str, edited: Result<SceneEdited, DeskError>| -> Outcome {
        let edited = edited.map_err(|error| format!("{what}: {error:?}"))?;
        let after = app.text();
        assert!(edited.step.is_some() && after != TEXT, "{what}");
        for (project, _) in [&person, &agent] {
            project.ask(Undo { scene: scene() }).wait()?;
            assert_eq!(app.text(), TEXT, "{what}");
            project.ask(Redo { scene: scene() }).wait()?;
            assert_eq!(app.text(), after, "{what}");
        }
        app.ask(Undo { scene: scene() })?;
        assert_eq!(app.text(), TEXT, "{what}");
        Ok(())
    };
    for (project, author) in [&person, &agent] {
        for edit in all_edits(house, door, sun) {
            let what = format!("{edit:?} by {author:?}");
            let mut question = command(scene(), vec![edit]);
            question.command.author = author.clone();
            check(&what, project.ask(question).wait())?;
        }
        let moves = MoveThings {
            scene: scene(),
            things: vec![sun],
            by: ThingMove::Move(Position::new(1.0, 0.0, 0.0).ok_or("a way")?),
            space: HandleSpace::World,
            author: author.clone(),
            gesture: None,
        };
        check("a move in the view", project.ask(moves).wait())?;
        let places = PlaceThings {
            scene: scene(),
            things: vec![sun],
            place: ThingPlace::LastIn(children(house)),
            author: author.clone(),
        };
        check("a move in the tree", project.ask(places).wait())?;
    }
    Ok(())
}

#[test]
fn what_was_copied_can_be_pasted() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let house = list(&app, ThingHolder::Top)?[0].0;
    let copied = app.ask(CopyThings {
        scene: scene(),
        things: vec![house],
    })?;
    let edited = app.edit(SceneEdit::Paste {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: copied.text,
    })?;
    let top = list(&app, ThingHolder::Top)?;
    // Its door came along and is not named.
    assert_eq!(edited.things, [top[2].0]);
    let names: Vec<String> = top.into_iter().map(|(_, name)| name).collect();
    assert_eq!(names, ["House", "Sun", "House2"]);
    Ok(())
}

#[test]
fn an_edit_that_does_not_work_has_a_reason_and_changes_nothing() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::KnowsNothing)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let house = list(&app, ThingHolder::Top)?[0].0;
    let door = list(&app, children(house))?[0].0;
    let gone = ThingNumber(999);
    let number = door.0.to_string();
    let many = format!("village::Many({})", "1,".repeat(1_000_001));
    let Err(Refusal::SceneNotReadable { reason, .. }) = parse(&many) else {
        return Err("a scene with too many values".into());
    };
    let expected = Reason::new(ReasonCode::TooManyValues).with("1000000");
    assert_eq!(reason, Some(expected));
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
            SceneEdit::AddPart {
                things: vec![door],
                part: many.as_str().into(),
            },
            ReasonCode::TooManyValues,
            vec!["1000000".to_owned()],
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
        assert_eq!(refused(app.edit(edit)), (0, code, values));
    }
    assert_eq!(app.text(), TEXT);
    assert!(!app.state()?.is_unsaved);
    let nobody = app.ask(ReadThing {
        scene: scene(),
        thing: gone,
    });
    assert_eq!(nobody, Err(DeskError::Refused(Refusal::NoSuchThing)));
    Ok(())
}

#[test]
fn long_lists_come_in_pieces() -> Outcome {
    let things: Vec<String> = (0..2500).map(|number| format!("#T{number}")).collect();
    let place = Place::with(&things.join("\n--\n"))?;
    let app = place.start()?;
    let mut found = 0;
    loop {
        let some = app.ask(ListThings {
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

/// Returns the names in the tree, each with a dot for each thing that it is in.
fn tree(app: &App) -> Outcome<Vec<String>> {
    let things = app.ask(ReadTree { scene: scene() })?.into_iter();
    let names = things.map(|thing| {
        let name = thing.info.name;
        let name = name.map(wrensmith_link::message::SceneText::into_string);
        let dots = ".".repeat(usize::try_from(thing.depth).expect("a few"));
        format!("{dots}{}", name.unwrap_or_default())
    });
    Ok(names.collect())
}

#[test]
fn things_go_to_another_place_of_the_tree_as_one_step() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let all = app.ask(ReadTree { scene: scene() })?;
    let [house, door, window, sun] = [0, 1, 2, 3].map(|at| all[at].info.thing);
    let goes = |things: &[ThingNumber], place| PlaceThings {
        scene: scene(),
        things: things.to_vec(),
        place,
        author: SceneAuthor::Person,
    };
    assert_eq!(tree(&app)?, ["House", ".Door", ".Window", "Sun"]);
    // Another order changes no place, so nobody asks the engine.
    app.ask(goes(&[window], ThingPlace::Before(door)))?;
    assert_eq!(tree(&app)?, ["House", ".Window", ".Door", "Sun"]);
    let into = goes(&[sun], ThingPlace::LastIn(children(house)));
    let (_, code, _) = refused(app.ask(into.clone()));
    assert_eq!(code, ReasonCode::ViewHasToRun);

    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let notes = app.ask(into)?.notes;
    let codes: Vec<_> = notes.iter().map(|note| note.code).collect();
    // The door and the window are in the house already.
    assert_eq!(codes, [ReasonCode::GotTransform, ReasonCode::OthersCanMove]);
    let names: Vec<_> = notes[0].values.iter().map(Text::as_str).collect();
    assert_eq!(names, ["House"]);
    let house_has_one = |app: &App| app.text().matches("transform::Transform").count() == 2;
    assert!(house_has_one(&app), "{}", app.text());
    assert_eq!(tree(&app)?, ["House", ".Window", ".Door", ".Sun"]);
    assert!(app.text().contains("x: 5.0"), "{}", app.text());
    app.ask(Undo { scene: scene() })?;
    assert_eq!(tree(&app)?, ["House", ".Window", ".Door", "Sun"]);
    assert!(!app.text().contains("x: 5.0") && !house_has_one(&app));
    let again = app.ask(Redo { scene: scene() })?;
    assert_eq!(again.things, [sun], "the house is not what it is about");
    assert!(app.text().contains("x: 5.0") && house_has_one(&app));
    app.ask(Undo { scene: scene() })?;
    let (_, code, _) = refused(app.ask(goes(&[house], ThingPlace::LastIn(children(door)))));
    assert_eq!(code, ReasonCode::IntoItself);
    let note = app
        .ask(goes(&[sun], ThingPlace::LastIn(children(door))))?
        .notes;
    let codes: Vec<_> = note.iter().map(|note| note.code).collect();
    assert_eq!(codes, [ReasonCode::ShapeChanged]);
    let before = tree(&app)?;
    let (_, code, _) = refused(app.ask(goes(&[sun], ThingPlace::LastIn(children(window)))));
    assert_eq!(code, ReasonCode::NoPlaceInside);
    assert_eq!(tree(&app)?, before);
    Ok(())
}

/// A component can bring the `Transform` that the file does not name, and only the engine knows that.
#[test]
fn a_named_place_changes_nothing_else_in_the_file() -> Outcome {
    let transform = "bevy_transform::components::transform::Transform";
    let text = format!("#House\nbevy_ecs::hierarchy::Children [\n    #Eye\n    {transform}\n]\n");
    for gets_one in [false, true] {
        let place = Place::with(&text)?;
        let app = place.start()?;
        let all = app.ask(ReadTree { scene: scene() })?;
        let [house, eye] = [0, 1].map(|at| all[at].info.thing);
        // No engine runs, and somebody else is named too.
        app.ask(MoveThings {
            scene: scene(),
            things: vec![eye],
            by: ThingMove::To {
                translation: Some([1.0, 2.0, 3.0]),
                rotation: None,
                without_transform: if gets_one {
                    vec![house, eye]
                } else {
                    vec![eye]
                },
            },
            space: HandleSpace::World,
            author: SceneAuthor::Person,
            gesture: None,
        })?;
        let at = "translation: glam::Vec3 { x: 1.0, y: 2.0, z: 3.0 }";
        let moved = text.replace(transform, &format!("{transform} {{ {at} }}"));
        if gets_one {
            assert_eq!(app.text().matches(transform).count(), 2, "{}", app.text());
        } else {
            assert_eq!(app.text(), moved);
        }
        app.ask(Undo { scene: scene() })?;
        assert_eq!(app.text(), text);
    }
    Ok(())
}

/// Another scene can bring things that this file does not name.
#[test]
fn only_a_holder_with_other_things_says_that_they_can_move() -> Outcome {
    let got = ReasonCode::GotTransform;
    for (holder, says) in [
        ("#House", vec![got]),
        ("#House\n:\"hut.bsn\"", vec![got, ReasonCode::OthersCanMove]),
    ] {
        let place = Place::with(&format!("{holder}\n--\n#Sun\n"))?;
        let app = place.start()?;
        let engine = FakeEngine::start(Manner::Good)?;
        app.project.draw_with(Some(Arc::clone(&engine.app)));
        let all = app.ask(ReadTree { scene: scene() })?;
        let [house, sun] = [0, 1].map(|at| all[at].info.thing);
        let edited = app.ask(PlaceThings {
            scene: scene(),
            things: vec![sun],
            place: ThingPlace::LastIn(children(house)),
            author: SceneAuthor::Person,
        })?;
        let codes: Vec<_> = edited.notes.iter().map(|note| note.code).collect();
        assert_eq!(codes, says, "{holder}");
        assert!(app.text().starts_with("#House"), "{}", app.text());
    }
    Ok(())
}

/// It would not help there. A text brings the box of a menu along without naming it.
#[test]
fn nothing_of_a_menu_gets_a_transform() -> Outcome {
    for part in [
        "bevy_ui::ui_node::Node",
        "bevy_ui::widget::text::Text(\"Play\")",
    ] {
        let text = TEXT.replacen("#House", &format!("#House\n{part}"), 1);
        let place = Place::with(&text)?;
        let app = place.start()?;
        let engine = FakeEngine::start(Manner::Good)?;
        app.project.draw_with(Some(Arc::clone(&engine.app)));
        let all = app.ask(ReadTree { scene: scene() })?;
        let [house, sun] = [0, 3].map(|at| all[at].info.thing);
        let edited = app.ask(PlaceThings {
            scene: scene(),
            things: vec![sun],
            place: ThingPlace::LastIn(children(house)),
            author: SceneAuthor::Person,
        })?;
        assert_eq!(edited.notes, [], "{part}");
        assert_eq!(app.text().matches("transform::Transform").count(), 1);
    }
    Ok(())
}

#[test]
fn things_go_into_a_group_and_out_again() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let all = app.ask(ReadTree { scene: scene() })?;
    let [door, sun] = [1, 3].map(|at| all[at].info.thing);
    let author = SceneAuthor::Person;
    let edited = app.ask(GroupThings {
        scene: scene(),
        things: vec![sun, door],
        author: author.clone(),
    })?;
    // It comes where the first one was, and the next choice is the group.
    assert_eq!(
        tree(&app)?,
        ["House", ".Group", "..Door", "..Sun", ".Window"]
    );
    let [group] = edited.things[..] else {
        return Err("one group".into());
    };
    assert!(
        app.text().contains("x: 1.0, y: 2.0, z: 3.0"),
        "{}",
        app.text()
    );
    let ungroup = |group| UngroupThings {
        scene: scene(),
        group,
        author: author.clone(),
    };
    // A door has a size, and the sun holds nothing.
    for thing in [door, sun] {
        let (_, code, _) = refused(app.ask(ungroup(thing)));
        assert_eq!(code, ReasonCode::NotAGroup);
    }
    let edited = app.ask(ungroup(group))?;
    assert_eq!(edited.things, [door, sun]);
    assert_eq!(tree(&app)?, ["House", ".Door", ".Sun", ".Window"]);
    for _ in 0..2 {
        app.ask(Undo { scene: scene() })?;
    }
    assert_eq!(app.text(), TEXT);
    Ok(())
}

const GROUPS: &str = "\
#Group
bevy_ecs::hierarchy::Children [
    #Door
    --
    #Window
]
--
#Sign Link(#Needed)
--
#Needed
bevy_ecs::hierarchy::Children [
    #Board
]
";

/// A person who closes hears that both were not done.
#[test]
fn a_group_that_the_busy_view_holds_up_counts_as_refused() -> Outcome {
    let place = Place::with(GROUPS)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Hangs)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let all = app.ask(ReadTree { scene: scene() })?;
    let [group, door] = [0, 1].map(|at| all[at].info.thing);
    let author = SceneAuthor::Person;
    let (_, code, _) = refused(app.ask(GroupThings {
        scene: scene(),
        things: vec![door],
        author: author.clone(),
    }));
    assert_eq!(code, ReasonCode::ViewTooBusy);
    assert_eq!(app.project.refused_edits(), 1);
    let (_, code, _) = refused(app.ask(UngroupThings {
        scene: scene(),
        group,
        author,
    }));
    assert_eq!(code, ReasonCode::ViewTooBusy);
    assert_eq!(app.project.refused_edits(), 2);
    assert_eq!(app.text(), GROUPS);
    Ok(())
}

#[test]
fn a_group_that_a_value_points_to_stays() -> Outcome {
    let place = Place::with(GROUPS)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let all = app.ask(ReadTree { scene: scene() })?;
    let ungroup = |at: usize| UngroupThings {
        scene: scene(),
        group: all[at].info.thing,
        author: SceneAuthor::Person,
    };
    let (_, code, _) = refused(app.ask(ungroup(4)));
    assert_eq!(code, ReasonCode::NameIsNeeded);
    assert_eq!(app.text(), GROUPS);
    app.ask(ungroup(0))?;
    app.ask(Undo { scene: scene() })?;
    assert_eq!(app.text(), GROUPS);
    Ok(())
}

/// The next key works on what is selected, so nobody may take a part of them for all.
#[test]
fn an_answer_says_when_it_does_not_name_everything() -> Outcome {
    let text = vec!["#Tree"; 1_001].join("\n--\n");
    let place = Place::with(&text)?;
    let app = place.start()?;
    let all = app.ask(ReadTree { scene: scene() })?;
    let things: Vec<_> = all.iter().map(|row| row.info.thing).collect();
    let part = "village::Tree".into();
    app.edit(SceneEdit::AddPart {
        things: things.clone(),
        part,
    })?;
    let edited = app.ask(Undo { scene: scene() })?;
    assert!(edited.has_others);
    app.edit(SceneEdit::Remove { things })?;
    let edited = app.ask(Undo { scene: scene() })?;
    assert_eq!((edited.things.len(), edited.has_others), (1_001, false));
    Ok(())
}

/// An agent does not see that a component does nothing, so the answer to its edit says it.
#[test]
fn an_edit_says_when_a_component_does_nothing_there() -> Outcome {
    const LINES: &str = "bevy_pbr::wireframe::Wireframe";
    const MESH: &str = "bevy_mesh::components::Mesh3d";
    let place = Place::with(
        "#Post\n--\n#Gate village::Gate\n--\n#Home :\"house.bsn\" bevy_ecs::hierarchy::Children [\n    #Door\n]\n",
    )?;
    let app = place.start()?;
    let top = list(&app, ThingHolder::Top)?;
    let [(post, _), (gate, _), (home, _)] = top[..] else {
        return Err(format!("{top:?}").into());
    };
    let all = app.ask(ReadTree { scene: scene() })?;
    let door = all.last().ok_or("no door")?.info.thing;
    let change = |edit| {
        let edits = vec![edit];
        app.ask(EditScene {
            scene: scene(),
            command: SceneCommand {
                name: None,
                author: SceneAuthor::Agent {
                    tool: Text::shortened("a tool"),
                    task: Text::shortened("the village"),
                },
                edits,
                gesture: None,
            },
        })
    };
    let add = |thing, part: &str| {
        change(SceneEdit::AddPart {
            things: vec![thing],
            part: part.into(),
        })
    };
    let note = add(post, LINES)?.notes.pop().ok_or("no note")?;
    assert_eq!(note.code, ReasonCode::Misplaced);
    let values: Vec<_> = note.values.iter().map(Text::as_str).collect();
    assert_eq!(values, [LINES, "a shape", MESH]);
    assert_eq!(add(post, MESH)?.notes, []);
    let without = change(SceneEdit::RemovePart {
        things: vec![post],
        part: MESH.into(),
    })?;
    let note = without.notes.first().ok_or("no note")?;
    assert_eq!(note.code, ReasonCode::Misplaced);
    assert_eq!(add(gate, LINES)?.notes, [], "the game knows what it brings");
    for thing in [home, door] {
        assert_eq!(add(thing, LINES)?.notes, [], "the house can have a shape");
    }
    Ok(())
}

#[test]
fn an_agent_changes_the_rows_of_a_list() -> Outcome {
    let text = "#Cart village::Way(wrensmith_loader::List(1, 2, 3)) // mine\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let cart = list(&app, ThingHolder::Top)?[0].0;
    let change = |field: &str, change| {
        let edit = SceneEdit::ChangeList {
            things: vec![cart],
            part: "village::Way".into(),
            field: field.into(),
            change,
        };
        app.edit(edit)
    };
    let add = |at| ListChange::Add {
        at,
        value: "9".into(),
    };
    let remove = |at, row: &str| ListChange::Remove {
        at,
        row: row.into(),
    };
    for (wanted, rows) in [
        (add(3), "1, 2, 3, 9"),
        (add(1), "1, 9, 2, 3"),
        (
            ListChange::Move {
                from: 0,
                to: 2,
                row: "1".into(),
            },
            "2, 3, 1",
        ),
        (remove(1, "2"), "1, 3"),
    ] {
        change("0", wanted)?;
        assert_eq!(app.text(), text.replace("1, 2, 3", rows));
        app.ask(Undo { scene: scene() })?;
        assert_eq!(app.text(), text);
    }
    for (field, wanted, code, row) in [
        ("0", add(4), ReasonCode::RowChanged, "4"),
        (
            "0",
            remove(u32::MAX, "1"),
            ReasonCode::RowChanged,
            "4294967295",
        ),
        // Somebody changed the list since the agent read it.
        ("0", remove(1, "3"), ReasonCode::RowChanged, "1"),
        ("0.1", add(0), ReasonCode::NoSuchValue, "0"),
    ] {
        let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = change(field, wanted)
        else {
            return Err("it is refused".into());
        };
        let reason = reason.ok_or("a reason")?;
        assert_eq!((reason.code, reason.values[0].as_str()), (code, row));
        assert_eq!(app.text(), text);
    }
    // A thing that is named twice loses one row.
    let twice = SceneEdit::ChangeList {
        things: vec![cart, cart],
        part: "village::Way".into(),
        field: "0".into(),
        change: remove(0, "1"),
    };
    app.edit(twice)?;
    assert_eq!(app.text(), text.replace("1, 2, 3", "2, 3"));
    Ok(())
}

/// The rows of a list that the file leaves out come from the engine, and then the whole list stands in the scene.
#[test]
fn a_list_that_the_file_leaves_out_needs_a_library_that_reads_it() -> Outcome {
    let text = "#Cart village::Way { speed: 1 }\n";
    let place = Place::with(text)?;
    let app = place.start()?;
    let engine = FakeEngine::start(Manner::Good)?;
    app.project.draw_with(Some(Arc::clone(&engine.app)));
    let cart = list(&app, ThingHolder::Top)?[0].0;
    let add_to = |part: &str| {
        app.edit(SceneEdit::ChangeList {
            things: vec![cart],
            part: part.into(),
            field: "stops".into(),
            change: ListChange::Add {
                at: 2,
                value: "3".into(),
            },
        })
    };
    app.project.game_reads_lists(ReadsLists::No);
    for part in ["village::Way", "::village::Way", "village :: Way"] {
        let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = add_to(part) else {
            return Err(format!("{part} is not refused").into());
        };
        assert_eq!(
            reason.map(|reason| reason.code),
            Some(ReasonCode::ListNeedsLibrary),
            "{part}"
        );
        assert_eq!(app.text(), text);
    }
    // The refusal names the edit that brings the list.
    let set = |field: &str| SceneEdit::SetValue {
        things: vec![cart],
        part: "village::Way".into(),
        field: field.into(),
        value: "3".into(),
    };
    let row = SceneEdit::ChangeList {
        things: vec![cart],
        part: "village::Way".into(),
        field: "stops".into(),
        change: ListChange::Add {
            at: 2,
            value: "3".into(),
        },
    };
    let both = command(scene(), vec![set("speed"), set("place.x"), row]);
    let Err(DeskError::Refused(Refusal::EditRefused { edit, .. })) = app.ask(both) else {
        return Err("it is refused".into());
    };
    assert_eq!(edit, 2);
    assert_eq!(app.text(), text);
    for (reads, notes) in [
        (ReadsLists::Yes, vec![]),
        (ReadsLists::Unknown, vec![ReasonCode::ListMayNeedLibrary]),
    ] {
        app.project.game_reads_lists(reads);
        let edited = add_to("village::Way")?;
        let found: Vec<_> = edited.notes.iter().map(|note| note.code).collect();
        assert_eq!(found, notes);
        let list = "stops: wrensmith_loader::List(1, 2, 3)";
        assert!(app.text().contains(list), "{}", app.text());
        app.ask(Undo { scene: scene() })?;
    }
    Ok(())
}

/// A game with an older library would leave the list out.
#[test]
fn the_first_list_of_a_scene_is_not_written_and_a_copied_one_stays_whole() -> Outcome {
    let place = Place::with(TEXT)?;
    let app = place.start()?;
    app.project.game_reads_lists(ReadsLists::No);
    let house = list(&app, ThingHolder::Top)?[0].0;
    let door = list(&app, children(house))?[0].0;
    let (things, size) = (vec![door], "village::Size");
    let row = "wrensmith_loader :: List(1, 2)";
    let way = format!("village::Way({row})");
    let set = SceneEdit::SetValue {
        things: things.clone(),
        part: size.into(),
        field: "0".into(),
        value: row.into(),
    };
    let add = SceneEdit::AddPart {
        things: things.clone(),
        part: way.as_str().into(),
    };
    let replace = SceneEdit::ReplacePart {
        things,
        part: size.into(),
        new: way.as_str().into(),
    };
    let new = SceneEdit::Add {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: format!("#Cart {way}").into(),
    };
    for edit in [&set, &add, &replace, &new] {
        let refused = app.edit(edit.clone());
        let Err(DeskError::Refused(Refusal::EditRefused { reason, .. })) = refused else {
            return Err("it is refused".into());
        };
        assert_eq!(
            reason.map(|reason| reason.code),
            Some(ReasonCode::ListNeedsLibrary)
        );
        assert_eq!(app.text(), TEXT);
    }
    let cart = format!("#Cart {way}");
    let paste = SceneEdit::Paste {
        place: ThingPlace::LastIn(ThingHolder::Top),
        things: cart.as_str().into(),
    };
    let edited = app.edit(paste.clone())?;
    let notes: Vec<_> = edited.notes.iter().map(|note| note.code).collect();
    assert_eq!(notes, [ReasonCode::ListNeedsLibrary]);
    assert!(app.text().contains(&cart));
    // The scene has one now, so the next one changes nothing for the game.
    for edit in [set, paste] {
        assert_eq!(app.edit(edit)?.notes, []);
    }
    Ok(())
}
