// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits with somebody who knows the types of the game.

use std::cell::RefCell;

use wrensmith_scene::{Author, Command, EditError, OpenScene, Step, Types};

use crate::{named, set};

/// Knows that a `Transform` has a `translation`, and notes what it was asked.
#[derive(Default)]
struct Known(RefCell<Vec<String>>);

impl Types for Known {
    fn whole_value(
        &self,
        parts: &[&str],
        way: &[Step],
        inside: &[Step],
        value: &str,
    ) -> Option<String> {
        let asked = format!("{parts:?} {way:?} {inside:?} {value}");
        self.0.borrow_mut().push(asked);
        let is_known = way == [Step::Name("translation".to_owned())];
        is_known.then(|| format!("Vec3 {{ x: 0.0, y: {value}, z: 0.0 }}"))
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
    let asked = types.0.borrow().join("\n");
    assert!(
        asked.contains(r#"["Transform { scale: 1 }", "Transform"]"#),
        "{asked}"
    );
    let text = scene.document().write();
    assert!(
        text.contains("translation: Vec3 { x: 0.0, y: 2.0, z: 0.0 }"),
        "{text}"
    );
    // Now the file has the value, so nobody is asked.
    set_with(&types, &mut scene, "translation.x").unwrap();
    assert_eq!(types.0.borrow().len(), 1);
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
