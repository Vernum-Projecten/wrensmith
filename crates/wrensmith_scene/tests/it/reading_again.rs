// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A file that changed outside the app (SAV-4).

use wrensmith_scene::{Author, Edit, OpenScene, ReadAgainError, ThingId};

use crate::{Outcome, named, run, set};

const SCENE: &str = "\
#House
Children [
    #Door Size(1)
    --
    Tree { age: 5 }
    --
    Tree { age: 9 }
    --
    #Roof
]
";

fn ids(scene: &OpenScene) -> Vec<ThingId> {
    scene.document().all_things()
}

#[test]
fn a_changed_file_is_read_again_and_things_stay_themselves() -> Outcome {
    let mut scene = OpenScene::from_file(SCENE)?;
    let before = ids(&scene);
    // One tree is older, the door moved to the end, and a window is new.
    let new = "\
#House
Children [
    Tree { age: 6 }
    --
    #Window
    --
    Tree { age: 9 }
    --
    #Roof
    Children [
        // now up here
        #Door Size(1)
    ]
]
";
    let done = scene.read_again(new)?;
    assert_eq!(scene.document().write(), new);
    assert!(!scene.has_unsaved_edits());
    let [house, door, young, old, roof] = before[..] else {
        panic!("five things");
    };
    let window = named(&scene, "Window");
    assert_eq!(ids(&scene), [house, young, window, old, roof, door]);
    assert_eq!(done.changes.added, [window]);
    assert_eq!(done.changes.moved, [door]);
    assert_eq!(done.changes.removed, []);
    let parts: Vec<ThingId> = done.changes.parts.iter().map(|part| part.thing).collect();
    assert_eq!(parts, [young]);
    // It is a step like any other, so it can be taken back.
    assert_eq!(scene.steps().next().unwrap().author, Author::AnotherProgram);
    scene.undo()?;
    assert_eq!(scene.document().write(), SCENE);
    assert_eq!(ids(&scene), before);
    assert!(scene.has_unsaved_edits());
    Ok(())
}

#[test]
fn unsaved_edits_stand_in_the_way_and_are_named() -> Outcome {
    let mut scene = OpenScene::from_file(SCENE)?;
    let door = named(&scene, "Door");
    run(&mut scene, set(door, "Size", "0", "2"))?;
    let mine = scene.document().write();
    let theirs = SCENE.replace("#Roof", "#Top");
    let Err(ReadAgainError::InTheWay(edits)) = scene.read_again(&theirs) else {
        panic!("the edit is unsaved");
    };
    assert_eq!(edits.edits.len(), 1);
    assert_eq!(edits.edits[0].detail.as_ref().unwrap().raw(), "Size.0");
    assert_eq!(scene.document().write(), mine);
    // The person takes the file, and undo still has the work.
    scene.read_again_over_edits(&theirs)?;
    assert_eq!(scene.document().write(), theirs);
    scene.undo()?;
    assert_eq!(scene.document().write(), mine);
    Ok(())
}

/// After undo behind a save, the file has more than the scene.
#[test]
fn undone_steps_that_were_saved_count_as_unsaved() -> Outcome {
    let mut scene = OpenScene::from_file(SCENE)?;
    let door = named(&scene, "Door");
    run(&mut scene, set(door, "Size", "0", "2"))?;
    let new = SCENE.replace("#Roof", "#Top");
    scene.read_again_over_edits(&new)?;
    scene.undo()?;
    let unsaved = scene.unsaved_edits();
    assert_eq!(unsaved.edits.len(), 1);
    assert!(!unsaved.edits[0].is_done);
    scene.redo()?;
    assert!(!scene.has_unsaved_edits());
    Ok(())
}

#[test]
fn a_file_that_is_half_written_changes_nothing() -> Outcome {
    let mut scene = OpenScene::from_file(SCENE)?;
    let half = &SCENE.replace("]\n", "");
    let Err(ReadAgainError::NoScene(mistake)) = scene.read_again(half) else {
        panic!("the bracket is missing");
    };
    assert_eq!(mistake.line, 10);
    assert_eq!(scene.document().write(), SCENE);
    Ok(())
}

#[test]
fn a_new_form_of_the_same_scene_changes_nothing_for_the_view() -> Outcome {
    let mut scene = OpenScene::from_file(SCENE)?;
    let before = ids(&scene);
    let new = SCENE
        .replace("    ", "\t")
        .replace("]\n", "\n// the end\n]\n");
    let done = scene.read_again(&new)?;
    assert!(done.changes.is_empty());
    assert_eq!(ids(&scene), before);
    assert_eq!(scene.document().write(), new);
    Ok(())
}

#[test]
fn things_with_the_same_name_keep_their_order() -> Outcome {
    let mut scene = OpenScene::from_file("#A B(1)\n--\n#A B(2)\n--\n#A B(3)\n")?;
    let before = ids(&scene);
    scene.read_again("#A B(1)\n--\n#A B(3)\n")?;
    assert_eq!(ids(&scene), [before[0], before[2]]);
    scene.undo()?;
    let edit = Edit::Remove {
        things: vec![before[1]],
    };
    run(&mut scene, edit)?;
    assert_eq!(scene.document().write(), "#A B(1)\n--\n#A B(3)\n");
    Ok(())
}

/// Another program wrote just what stands in the scene, or a crash came right after a save.
#[test]
fn a_file_with_the_unsaved_edits_in_it_stands_in_no_way() -> Outcome {
    let mut scene = OpenScene::from_file("#Door\nSize(1)\n")?;
    let door = named(&scene, "Door");
    run(&mut scene, set(door, "Size", "0", "2"))?;
    let done = scene.read_again("#Door\nSize(2)\n")?;
    assert_eq!(done.step, None);
    assert!(!scene.has_unsaved_edits());
    Ok(())
}
