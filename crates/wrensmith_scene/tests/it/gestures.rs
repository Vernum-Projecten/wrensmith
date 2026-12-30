// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Steps, gestures and the way through the list (SAV-1, SAV-2, SAV-6).

use wrensmith_scene::{Author, Command, Edit, Gesture, HistoryLimits, OpenScene, Place, StepId};

use crate::{Outcome, named, run, set};

fn drag(scene: &mut OpenScene, gesture: u64, x: usize) -> StepId {
    let things = scene.document().all_things();
    let edit = Edit::SetValue {
        things,
        part: "At".to_owned(),
        field: "x".parse().unwrap(),
        value: x.to_string(),
    };
    let command = Command::new(Author::Person, vec![edit]).during(Gesture(gesture));
    scene.run(&command).unwrap().step.unwrap()
}

#[test]
fn a_drag_is_one_step() -> Outcome {
    let first = "#A At { x: 0 }\n--\n#B At { x: 0 }\n";
    let mut scene = OpenScene::from_file(first)?;
    let steps: Vec<StepId> = (1..50).map(|x| drag(&mut scene, 1, x)).collect();
    assert!(steps.iter().all(|step| *step == steps[0]));
    let other = drag(&mut scene, 2, 70);
    assert_ne!(other, steps[0]);
    assert_eq!(scene.steps().count(), 2);
    scene.undo()?;
    assert_eq!(scene.document().write(), first.replace("x: 0", "x: 49"));
    scene.undo()?;
    assert_eq!(scene.document().write(), first);
    scene.redo()?;
    assert_eq!(scene.document().write(), first.replace("x: 0", "x: 49"));
    Ok(())
}

/// The moment of a save is a place to come back to, also in the middle of a drag.
#[test]
fn a_save_divides_a_drag() -> Outcome {
    let mut scene = OpenScene::from_file("#A At { x: 0 }\n")?;
    let first = drag(&mut scene, 1, 1);
    assert_eq!(scene.to_save().text(), "#A At { x: 1 }\n");
    assert_ne!(drag(&mut scene, 1, 2), first);
    Ok(())
}

#[test]
fn a_new_edit_ends_what_could_be_done_again() -> Outcome {
    let mut scene = OpenScene::from_file("#A At { x: 0 }\n")?;
    let thing = named(&scene, "A");
    run(&mut scene, set(thing, "At", "x", "1"))?;
    run(&mut scene, set(thing, "At", "x", "2"))?;
    scene.undo()?;
    assert_eq!(scene.steps().filter(|step| !step.is_done).count(), 1);
    run(&mut scene, set(thing, "At", "x", "3"))?;
    assert_eq!(scene.redo()?, None);
    assert_eq!(scene.document().write(), "#A At { x: 3 }\n");
    Ok(())
}

#[test]
fn any_step_can_be_reached() -> Outcome {
    let mut scene = OpenScene::from_file("#A At { x: 0 }\n")?;
    let thing = named(&scene, "A");
    let mut steps = Vec::new();
    for x in 1..5 {
        let done = run(&mut scene, set(thing, "At", "x", &x.to_string()))?;
        steps.push(done.step.unwrap());
    }
    for (step, x) in [(1, 2), (3, 4), (0, 1), (0, 1), (2, 3)] {
        scene.go_to(Some(steps[step]))?;
        assert_eq!(scene.document().write(), format!("#A At {{ x: {x} }}\n"));
    }
    scene.go_to(None)?;
    assert!(!scene.has_unsaved_edits());
    assert_eq!(scene.go_to(Some(StepId::from_number(99)))?, None);
    Ok(())
}

#[test]
fn a_thing_keeps_its_identity_through_undo() -> Outcome {
    let mut scene = OpenScene::from_file("#A\n--\n#A\n--\n#B\n")?;
    let all = scene.document().all_things();
    run(
        &mut scene,
        Edit::Remove {
            things: vec![all[1]],
        },
    )?;
    assert!(scene.document().thing(all[1]).is_none());
    let done = scene.undo()?.unwrap();
    assert_eq!(done.changes.added, [all[1]]);
    assert_eq!(scene.document().all_things(), all);
    let place = Place::Before(all[0]);
    let edit = Edit::Move {
        things: vec![all[2]],
        place,
    };
    assert_eq!(run(&mut scene, edit)?.changes.moved, [all[2]]);
    assert_eq!(scene.document().all_things(), [all[2], all[0], all[1]]);
    Ok(())
}

#[test]
fn the_newest_step_stays_in_a_small_list() -> Outcome {
    let mut scene = OpenScene::from_file("#A Text(\"\")\n")?;
    scene.set_limits(HistoryLimits {
        steps: 100,
        bytes: 1,
    });
    let thing = named(&scene, "A");
    for text in ["\"one\"", "\"two\""] {
        run(&mut scene, set(thing, "Text", "0", text))?;
        assert_eq!(scene.steps().count(), 1);
    }
    scene.undo()?;
    assert_eq!(scene.document().write(), "#A Text(\"one\")\n");
    // The file has a text that no step leads to any more.
    assert!(scene.has_unsaved_edits());
    assert!(scene.unsaved_edits().and_older);
    Ok(())
}
