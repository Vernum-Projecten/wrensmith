// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits with somebody who knows the types of the game.

use std::cell::RefCell;

use wrensmith_scene::{
    Author, Command, Edit, EditError, FoundValues, MissingValue, OpenScene, RowChange, Step, Types,
};

use crate::{named, run, set};

/// The rows that a `Way` starts with.
const STOPS: &str = "wrensmith_loader::List(1, 2)";

/// Knows that a `Transform` has a `translation`, and notes what it was asked.
#[derive(Default)]
struct Known(RefCell<Vec<MissingValue>>);

impl Types for Known {
    fn whole_value(&self, missing: &MissingValue) -> Option<String> {
        self.0.borrow_mut().push(missing.clone());
        let way = missing.field.steps().get(..missing.outer)?;
        let value = missing.value.as_deref().unwrap_or("1.0");
        match way {
            [] if missing.part == "Shape" => Some(format!("Shape::Round {{ radius: {value} }}")),
            [] if missing.part == "Transform" => Some(format!(
                "Transform {{ translation: Vec3 {{ y: {value} }} }}"
            )),
            [] if missing.part == "Way" => Some(format!("Way {{ stops: {STOPS} }}")),
            [Step::Name(name)] if name == "stops" => Some(STOPS.to_owned()),
            [Step::Name(name)] if name == "translation" => Some(format!("Vec3 {{ y: {value} }}")),
            _ => None,
        }
    }
}

fn set_with(types: &Known, scene: &mut OpenScene, field: &str) -> Result<(), EditError> {
    let edit = set(named(scene, "A"), "Transform", field, "2.0");
    let command = Command::new(Author::Person, vec![edit]);
    let done = scene.run_knowing(&command, types);
    done.map(drop).map_err(|error| error.reason)
}

#[test]
fn the_values_beside_a_new_one_come_from_the_type() {
    let before = "#A Transform { scale: 1 } Other Transform\n";
    let mut scene = OpenScene::from_file(before).unwrap();
    let types = Known::default();
    set_with(&types, &mut scene, "translation.y").unwrap();
    // The first question is whether the bare name is a choice.
    let asked = types.0.borrow()[1].clone();
    assert_eq!(asked.parts, ["Transform { scale: 1 }", "Transform"]);
    assert_eq!((asked.outer, asked.thing), (1, None));
    let text = scene.document().write();
    assert!(text.contains("translation: Vec3 { y: 2.0 }"), "{text}");
    // Now the file has the value, so nobody is asked.
    set_with(&types, &mut scene, "translation.x").unwrap();
    assert_eq!(types.0.borrow().len(), 2);
    assert_eq!(scene.steps().count(), 2);
    scene.undo().unwrap();
    assert_eq!(scene.document().write(), text);
    scene.undo().unwrap();
    assert_eq!(scene.document().write(), before);
}

#[test]
fn a_type_that_nobody_knows_changes_nothing() {
    let before = "#A Transform\n";
    let mut scene = OpenScene::from_file(before).unwrap();
    let refused = set_with(&Known::default(), &mut scene, "rotation.x");
    assert_eq!(refused, Err(EditError::ValueNotWritten(0)));
    assert_eq!(scene.document().write(), before);
}

/// Another scene or another part brings it along, and the first value of a person makes it a part of the thing.
#[test]
fn a_value_of_a_part_that_the_file_does_not_have_adds_it() {
    let before = "#A :\"tree.bsn\" Other // mine\n";
    let mut scene = OpenScene::from_file(before).unwrap();
    let thing = named(&scene, "A");
    let types = Known::default();
    set_with(&types, &mut scene, "translation.y").unwrap();
    let asked = types.0.borrow()[0].clone();
    assert_eq!((asked.outer, asked.thing), (0, Some(thing)));
    assert_eq!(asked.parts, [""; 0]);
    let text = scene.document().write();
    let part = "Transform { translation: Vec3 { y: 2.0 } }";
    assert!(text.contains(part), "{text}");
    scene.undo().unwrap();
    assert_eq!(scene.document().write(), before);
    // Without somebody who knows the type, nobody can.
    let edit = set(thing, "Transform", "translation.y", "2.0");
    run(&mut scene, edit).unwrap_err();
    for part in ["@Transform", "#A", "no part", "Gone"] {
        let command = Command::new(Author::Person, vec![set(thing, part, "a", "2.0")]);
        scene.run_knowing(&command, &types).unwrap_err();
    }
    assert_eq!(scene.document().write(), before);
}

/// The key of such a part has the name of the choice in it, and the type is enough to find it.
#[test]
fn a_part_that_is_a_choice_is_found_by_its_type() {
    let before = "#A Shape::Round { radius: 1 } Shapes\n";
    let mut scene = OpenScene::from_file(before).unwrap();
    let thing = named(&scene, "A");
    run(&mut scene, set(thing, "Shape", "radius", "2")).unwrap();
    let text = scene.document().write();
    assert!(text.contains("Shape::Round { radius: 2 }"), "{text}");
    let things = vec![thing];
    let (part, new) = ("Shape".to_owned(), "Shape::Point".to_owned());
    run(&mut scene, Edit::ReplacePart { things, part, new }).unwrap();
    assert_eq!(scene.document().write(), "#A Shape::Point Shapes\n");
    let (things, part) = (vec![thing], "Shape".to_owned());
    run(&mut scene, Edit::RemovePart { things, part }).unwrap();
    assert_eq!(scene.document().write(), "#A Shapes\n");
    // The first value brings the choice that the thing has.
    let command = Command::new(Author::Person, vec![set(thing, "Shape", "radius", "3")]);
    scene.run_knowing(&command, &Known::default()).unwrap();
    let text = scene.document().write();
    assert!(text.contains("Shape::Round { radius: 3 }"), "{text}");
}

/// The file has the lens of a camera as `Projection`, and that stands for the choice `Perspective`. A value behind the
/// bare name made a part that nobody can read.
#[test]
fn a_bare_name_of_a_choice_gets_the_choice_with_its_value() {
    let before = "#A Shape // mine\n";
    let mut scene = OpenScene::from_file(before).unwrap();
    let edit = set(named(&scene, "A"), "Shape", "radius", "3");
    let command = Command::new(Author::Person, vec![edit]);
    scene.run_knowing(&command, &Known::default()).unwrap();
    let text = scene.document().write();
    assert_eq!(text, "#A Shape::Round { radius: 3 } // mine\n");
    scene.undo().unwrap();
    assert_eq!(scene.document().write(), before);
}

#[test]
fn the_next_steps_are_those_of_undo_and_redo() {
    let mut scene = OpenScene::from_file("#A Transform\n").unwrap();
    assert_eq!((scene.next_undo(), scene.next_redo()), (None, None));
    set_with(&Known::default(), &mut scene, "scale").unwrap();
    let step = scene.next_undo().unwrap();
    assert!(scene.step(step).unwrap().is_done);
    assert_eq!(scene.undo().unwrap().unwrap().step, Some(step));
    assert_eq!((scene.next_undo(), scene.next_redo()), (None, Some(step)));
    assert!(!scene.step(step).unwrap().is_done);
}

/// Another editor wrote such a value as `{ 0: ... }`, and could not read the scene again.
#[test]
fn a_value_without_a_name_keeps_its_form() {
    let door = "village::Door(village::State::Open)";
    let deep =
        "village::Deep(village::Inner(village::Kind::Both(1, village::Last { size: 2 })), 5)";
    let before = format!("#A\n{door}\n{deep}\nvillage::Empty\n");
    let mut scene = OpenScene::from_file(&before).unwrap();
    let thing = named(&scene, "A");
    let mut change = |edit: Edit, expected: &str| {
        run(&mut scene, edit).unwrap();
        let text = scene.document().write();
        assert!(text.contains(expected), "{expected} is not in {text}");
        let again = OpenScene::from_file(&text).unwrap();
        assert_eq!(again.document().write(), text);
    };
    change(
        set(
            thing,
            "village::Door",
            "0",
            "village::State::Shut(village::Lock(3))",
        ),
        "village::Door(village::State::Shut(village::Lock(3)))",
    );
    change(
        set(thing, "village::Door", "0.0.0", "village::Key { teeth: 4 }"),
        "village::Door(village::State::Shut(village::Lock(village::Key { teeth: 4 })))",
    );
    change(
        set(thing, "village::Deep", "0.0.1.size", "7"),
        "village::Deep(village::Inner(village::Kind::Both(1, village::Last { size: 7 })), 5)",
    );
    change(
        set(thing, "village::Deep", "1", "Some(village::Kind::None)"),
        "village::Last { size: 7 })), Some(village::Kind::None))",
    );
    change(
        set(thing, "village::Empty", "0", "village::State::Open"),
        "village::Empty(village::State::Open)",
    );
    change(
        Edit::AddPart {
            things: vec![thing],
            part: "village::New(village::State::Open)".to_owned(),
        },
        "village::New(village::State::Open)",
    );
    while scene.undo().unwrap().is_some() {}
    assert_eq!(scene.document().write(), before);
    let refused = Edit::AddPart {
        things: vec![thing],
        part: "village::Other { 0: village::State::Open }".to_owned(),
    };
    run(&mut scene, refused).unwrap_err();
    assert_eq!(scene.document().write(), before);
}

/// The file says all rows of a list or none. So the ones of the type are written before one of them changes.
#[test]
fn a_list_that_the_file_leaves_out_is_written_before_a_row_changes() {
    let before = "#A Way // mine\n--\n#B Way { stops: wrensmith_loader::List(7), speed: 1 }\n--\n#C :\"way.bsn\"\n";
    let mut scene = OpenScene::from_file(before).unwrap();
    let change = |change| {
        let edit = Edit::ChangeList {
            things: scene.document().all_things(),
            part: "Way".to_owned(),
            field: "stops".parse().unwrap(),
            change,
        };
        Command::new(Author::Person, vec![edit])
    };
    let add = change(RowChange::Add {
        at: 0,
        value: "9".to_owned(),
    });
    let (gone, moved) = (
        change(RowChange::Remove {
            at: 1,
            row: "2".to_owned(),
        }),
        change(RowChange::Move {
            from: 1,
            to: 0,
            row: "2".to_owned(),
        }),
    );
    let known = Known::default();
    // One question is enough for all of them.
    let mut found = FoundValues::default();
    for missing in scene.missing_values(&add, &found) {
        let whole = known.whole_value(&missing);
        found.add(missing, whole);
    }
    assert_eq!(scene.missing_values(&add, &found), []);
    scene.run_knowing(&add, &found).unwrap();
    let after = "#A Way { stops: wrensmith_loader::List(9, 1, 2) } // mine\n--\n\
                 #B Way { stops: wrensmith_loader::List(9, 7), speed: 1 }\n--\n\
                 #C :\"way.bsn\" Way { stops: wrensmith_loader::List(9, 1, 2) }\n";
    assert_eq!(scene.document().write(), after);
    scene.undo().unwrap();
    assert_eq!(scene.document().write(), before);
    // One of them has no such row, so nothing changes.
    for command in [&gone, &moved] {
        let refused = scene.run_knowing(command, &known).unwrap_err();
        assert_eq!(refused.reason, EditError::NoRow(1));
        assert_eq!(scene.document().write(), before);
    }
    // Without somebody who knows the type, nobody knows its rows.
    let refused = scene.run(&add).unwrap_err();
    assert_eq!(refused.reason, EditError::ValueNotWritten(0));
    assert_eq!(scene.document().write(), before);
}

/// Each change sees what the one before it left, and the line ends of Windows stay.
#[test]
fn several_rows_change_in_one_step_with_undo_and_redo() {
    let before = "#A Way {\r\n    stops: wrensmith_loader::List(\r\n        // one\r\n        1,\r\n        2,\r\n    ),\r\n}\r\n";
    let mut scene = OpenScene::from_file(before).unwrap();
    let edit = |change| Edit::ChangeList {
        things: scene.document().all_things(),
        part: "Way".to_owned(),
        field: "stops".parse().unwrap(),
        change,
    };
    let row = |row: &str| row.to_owned();
    let edits = vec![
        edit(RowChange::Add {
            at: 1,
            value: row("7"),
        }),
        edit(RowChange::Move {
            from: 0,
            to: 2,
            row: row("1"),
        }),
        edit(RowChange::Remove {
            at: 1,
            row: row("2"),
        }),
    ];
    scene.run(&Command::new(Author::Person, edits)).unwrap();
    let after = before.replace(
        "        // one\r\n        1,\r\n        2,\r\n",
        "        7,\r\n        // one\r\n        1,\r\n",
    );
    assert_eq!(scene.document().write(), after);
    assert_eq!(scene.steps().count(), 1);
    scene.undo().unwrap();
    assert_eq!(scene.document().write(), before);
    scene.redo().unwrap();
    assert_eq!(scene.document().write(), after);
}
