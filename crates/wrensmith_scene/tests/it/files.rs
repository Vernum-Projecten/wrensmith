// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Scenes on the disk (SAV-2, SAV-4, SAV-5).

use std::fs;

use tempfile::tempdir;
use wrensmith_project::ProjectRoot;
use wrensmith_scene::OpenScene;
use wrensmith_scene::file::{Fingerprint, Look, ReadError, SaveSceneError, look, read};

use crate::{Outcome, named, run, set};

const SCENE: &str = "#Door // of oak\r\nSize(1)\r\n";

#[test]
fn a_scene_is_saved_and_only_the_edit_differs() -> Outcome {
    let folder = tempdir()?;
    let path = ProjectRoot::open(folder.path())?.resolve("door.bsn")?;
    fs::write(path.absolute(), SCENE)?;
    let mut scene = OpenScene::from_file(&read(path.absolute())?)?;
    let door = named(&scene, "Door");
    run(&mut scene, set(door, "Size", "0", "2"))?;
    let to_save = scene.to_save();
    // The person works on while the disk is busy.
    run(&mut scene, set(door, "Size", "0", "3"))?;
    scene.was_saved(to_save.save(&path)?);
    assert_eq!(
        fs::read_to_string(path.absolute())?,
        SCENE.replace('1', "2")
    );
    assert_eq!(scene.unsaved_edits().edits.len(), 1);
    scene.undo()?;
    assert!(!scene.has_unsaved_edits());
    assert_eq!(look(path.absolute(), &scene.known())?, Look::Same);
    Ok(())
}

#[test]
fn a_save_does_not_go_over_the_work_of_another_program() -> Outcome {
    let folder = tempdir()?;
    let path = ProjectRoot::open(folder.path())?.resolve("door.bsn")?;
    fs::write(path.absolute(), SCENE)?;
    let mut scene = OpenScene::from_file(SCENE)?;
    let door = named(&scene, "Door");
    run(&mut scene, set(door, "Size", "0", "2"))?;
    fs::write(path.absolute(), "#Gate")?;
    let refused = scene.to_save().save(&path);
    assert!(matches!(refused, Err(SaveSceneError::ChangedOutside)));
    assert_eq!(fs::read_to_string(path.absolute())?, "#Gate");
    let theirs = Look::Changed("#Gate".to_owned());
    assert_eq!(look(path.absolute(), &scene.known())?, theirs);
    // The person keeps the own version.
    scene.keep_over(Fingerprint::of(b"#Gate"));
    assert!(scene.has_unsaved_edits());
    let saved = scene.to_save().save(&path)?;
    scene.was_saved(saved);
    assert_eq!(
        fs::read_to_string(path.absolute())?,
        scene.document().write()
    );
    Ok(())
}

#[test]
fn a_file_that_is_no_scene_any_more_is_saved_over_when_the_person_says_so() -> Outcome {
    let folder = tempdir()?;
    let path = ProjectRoot::open(folder.path())?.resolve("door.bsn")?;
    let too_large = vec![b' '; (16 << 20) + 1];
    for content in [b"#A\n\xff\xfe\0".as_slice(), &too_large] {
        fs::write(path.absolute(), SCENE)?;
        let mut scene = OpenScene::from_file(SCENE)?;
        fs::write(path.absolute(), content)?;
        let refused = scene.to_save().save(&path);
        assert!(matches!(refused, Err(SaveSceneError::ChangedOutside)));
        let now = match look(path.absolute(), &scene.known())? {
            Look::NoText {
                line: 2,
                fingerprint,
            }
            | Look::TooLarge(fingerprint) => fingerprint,
            other => return Err(format!("{other:?}").into()),
        };
        assert_eq!(now, Fingerprint::of(content));
        scene.keep_over(now);
        let saved = scene.to_save().save(&path)?;
        scene.was_saved(saved);
        assert_eq!(read(path.absolute())?, SCENE);
        assert!(!scene.has_unsaved_edits());
    }
    Ok(())
}

/// The person saves twice while the disk is busy with the first.
#[test]
fn a_save_that_is_on_its_way_is_no_change_from_outside() -> Outcome {
    let folder = tempdir()?;
    let path = ProjectRoot::open(folder.path())?.resolve("door.bsn")?;
    fs::write(path.absolute(), SCENE)?;
    let mut scene = OpenScene::from_file(SCENE)?;
    let door = named(&scene, "Door");
    run(&mut scene, set(door, "Size", "0", "2"))?;
    let first = scene.to_save();
    run(&mut scene, set(door, "Size", "0", "3"))?;
    let second = scene.to_save();
    let first = first.save(&path)?;
    assert_eq!(look(path.absolute(), &scene.known())?, Look::Same);
    let second = second.save(&path)?;
    // The news of the first comes last, and is old by then.
    scene.was_saved(second);
    scene.was_saved(first);
    assert!(!scene.has_unsaved_edits());
    assert_eq!(look(path.absolute(), &scene.known())?, Look::Same);
    // What another program writes now is still noticed.
    fs::write(path.absolute(), SCENE)?;
    assert!(matches!(
        scene.to_save().save(&path),
        Err(SaveSceneError::ChangedOutside)
    ));
    Ok(())
}

#[test]
fn a_new_scene_does_not_go_over_a_file_that_is_there() -> Outcome {
    let folder = tempdir()?;
    let path = ProjectRoot::open(folder.path())?.resolve("scenes/new.bsn")?;
    let mut scene = OpenScene::new("#A\n")?;
    assert!(scene.has_unsaved_edits());
    let saved = scene.to_save().save(&path)?;
    scene.was_saved(saved);
    assert!(!scene.has_unsaved_edits());
    let mut other = OpenScene::new("#B\n")?;
    assert!(matches!(
        other.to_save().save(&path),
        Err(SaveSceneError::ChangedOutside)
    ));
    // Only when the person wants it.
    other.keep_over(Fingerprint::of(b"#A\n"));
    other.to_save().save(&path)?;
    assert_eq!(read(path.absolute())?, "#B\n");
    Ok(())
}

#[test]
fn a_file_that_is_gone_leaves_the_scene_unsaved() -> Outcome {
    let folder = tempdir()?;
    let path = folder.path().join("door.bsn");
    let mut scene = OpenScene::from_file(SCENE)?;
    assert_eq!(look(&path, &scene.known())?, Look::Gone);
    scene.file_is_gone();
    assert!(scene.has_unsaved_edits());
    Ok(())
}

#[test]
fn what_is_no_scene_file_is_refused() -> Outcome {
    let folder = tempdir()?;
    assert!(matches!(read(folder.path()), Err(ReadError::NotAFile(_))));
    let path = folder.path().join("a.bsn");
    assert!(matches!(read(&path), Err(ReadError::System { .. })));
    fs::write(&path, b"#A\n\xff")?;
    assert!(matches!(
        read(&path),
        Err(ReadError::NotText { line: 2, .. })
    ));
    fs::File::create(&path)?.set_len((16 << 20) + 1)?;
    assert!(matches!(read(&path), Err(ReadError::TooLarge(_))));
    Ok(())
}
