// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Scenes on the disk (SAV-2, SAV-4, SAV-5).

use std::fs;

use tempfile::tempdir;
use wrensmith_project::ProjectRoot;
use wrensmith_scene::file::{
    Fingerprint, Look, ReadError, Recovery, SaveSceneError, SceneName, look, read,
};
use wrensmith_scene::{Author, Command, Gesture, OpenScene, ReadAgainError};

use crate::{Outcome, named, run, set};

const SCENE: &str = "#Door // of oak\r\nSize(1)\r\n";

#[test]
fn a_scene_is_saved_and_only_the_edit_differs() -> Outcome {
    let folder = tempdir()?;
    let path = ProjectRoot::open(folder.path())?.resolve("door.bsn")?;
    fs::write(path.absolute(), SCENE)?;
    let mut scene = OpenScene::from_file(&read(&path)?)?;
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
    assert_eq!(look(&path, &scene.known())?, Look::Same);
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
    assert_eq!(look(&path, &scene.known())?, theirs);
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
        let now = match look(&path, &scene.known())? {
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
        assert_eq!(read(&path)?, SCENE);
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
    assert_eq!(look(&path, &scene.known())?, Look::Same);
    let second = second.save(&path)?;
    // The news of the first comes last, and is old by then.
    scene.was_saved(second);
    scene.was_saved(first);
    assert!(!scene.has_unsaved_edits());
    assert_eq!(look(&path, &scene.known())?, Look::Same);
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
    assert_eq!(read(&path)?, "#B\n");
    Ok(())
}

#[test]
fn a_file_that_is_gone_leaves_the_scene_unsaved() -> Outcome {
    let folder = tempdir()?;
    let path = ProjectRoot::open(folder.path())?.resolve("door.bsn")?;
    let mut scene = OpenScene::from_file(SCENE)?;
    assert_eq!(look(&path, &scene.known())?, Look::Gone);
    scene.file_is_gone();
    assert!(scene.has_unsaved_edits());
    Ok(())
}

/// The save ends only after the person went another way, and it put the work of the other program into the file.
#[test]
fn a_late_save_tells_that_the_file_has_the_work_of_others() -> Outcome {
    let folder = tempdir()?;
    fs::write(folder.path().join("a.bsn"), "#A Size(5)\n")?;
    let path = ProjectRoot::open(folder.path())?.resolve("a.bsn")?;
    let mut scene = OpenScene::from_file("#A Size(1)\n")?;
    let a = named(&scene, "A");
    scene.read_again("#A Size(5)\n")?;
    run(&mut scene, set(a, "Size", "0", "6"))?;
    let on_its_way = scene.to_save();
    scene.undo()?;
    assert!(!scene.lacks_work_of_others());
    scene.undo()?;
    assert!(scene.lacks_work_of_others());

    // A drag that is called off changes nothing about it.
    let edit = set(a, "Size", "0", "7");
    scene.run(&Command::new(Author::Person, vec![edit]).during(Gesture(1)))?;
    assert!(scene.lacks_work_of_others());
    scene.cancel(Gesture(1))?;
    scene.redo()?;
    assert!(!scene.lacks_work_of_others());
    scene.undo()?;

    run(&mut scene, set(a, "Size", "0", "8"))?;
    scene.was_saved(on_its_way.save(&path)?);
    assert!(scene.lacks_work_of_others());
    let Look::Changed(text) = look(&path, &scene.known())? else {
        return Err("the file is another one".into());
    };
    assert_eq!(text, "#A Size(6)\n");
    scene.keep_over(Fingerprint::of(text.as_bytes()));
    assert_eq!(look(&path, &scene.known())?, Look::Same);
    Ok(())
}

/// As when somebody changes the branch in Git and goes back.
#[test]
fn a_file_that_comes_back_is_taken_when_nobody_edited_the_scene() -> Outcome {
    let edited = || -> Result<OpenScene, Box<dyn std::error::Error>> {
        let mut scene = OpenScene::from_file("#A Size(1)\n")?;
        let a = named(&scene, "A");
        run(&mut scene, set(a, "Size", "0", "2"))?;
        scene.read_again("#A Size(2)\n")?;
        Ok(scene)
    };
    let new = "#A Size(5)\n";
    let mut scene = edited()?;
    scene.file_is_gone();
    // It can go again before somebody looks.
    scene.file_is_gone();
    // A crash in between changes nothing.
    let mut back =
        Recovery::open(Recovery::of(&scene, &SceneName::new("a.bsn", None)).bytes())?.scene;
    for scene in [&mut scene, &mut back] {
        scene.read_again(new)?;
        assert_eq!(scene.document().write(), new);
        assert!(!scene.has_unsaved_edits());
        scene.undo()?;
        assert_eq!(scene.document().write(), "#A Size(2)\n");
        assert!(matches!(
            scene.read_again("#A Size(6)\n"),
            Err(ReadAgainError::InTheWay(_))
        ));
    }

    // With an edit, also with one that was undone, the person decides.
    let mut scene = edited()?;
    scene.file_is_gone();
    let a = named(&scene, "A");
    run(&mut scene, set(a, "Size", "0", "3"))?;
    assert!(matches!(
        scene.read_again(new),
        Err(ReadAgainError::InTheWay(_))
    ));
    scene.undo()?;
    scene.undo()?;
    assert!(matches!(
        scene.read_again(new),
        Err(ReadAgainError::InTheWay(_))
    ));
    // What was unsaved before it went stays the work of the person too.
    let mut scene = edited()?;
    let a = named(&scene, "A");
    run(&mut scene, set(a, "Size", "0", "3"))?;
    scene.file_is_gone();
    assert!(matches!(
        scene.read_again(new),
        Err(ReadAgainError::InTheWay(_))
    ));
    Ok(())
}

/// A crash in the middle of a save leaves the old or the new file, and both are known.
#[test]
fn a_scene_that_comes_back_knows_its_saves() -> Outcome {
    let folder = tempdir()?;
    let path = ProjectRoot::open(folder.path())?.resolve("a.bsn")?;
    let mut scene = OpenScene::from_file("#A Size(1)\n")?;
    let a = named(&scene, "A");
    run(&mut scene, set(a, "Size", "0", "2"))?;
    let save = scene.to_save();
    run(&mut scene, set(a, "Size", "0", "3"))?;
    let back = Recovery::open(Recovery::of(&scene, &SceneName::new("a.bsn", None)).bytes())?.scene;
    assert!(back.has_unsaved_edits());
    for text in ["#A Size(1)\n", save.text()] {
        fs::write(path.absolute(), text)?;
        assert_eq!(look(&path, &back.known())?, Look::Same);
    }
    fs::write(path.absolute(), "#A Size(4)\n")?;
    assert!(matches!(look(&path, &back.known())?, Look::Changed(_)));
    Ok(())
}

#[test]
fn damaged_edits_are_put_aside() -> Outcome {
    let folder = tempdir()?;
    let scene = OpenScene::from_file(SCENE)?;
    let mut places = Vec::new();
    for _ in 0..3 {
        Recovery::of(&scene, &SceneName::new("/a/Door.bsn", None)).save(folder.path())?;
        places.push(Recovery::put_aside(
            folder.path(),
            &SceneName::new("/a/Door.bsn", None),
        )?);
    }
    assert_eq!(Recovery::left_behind(folder.path())?.len(), 0);
    places.dedup();
    assert_eq!(places.len(), 3, "none goes over another one");
    for place in places {
        assert!(Recovery::read(&place).is_ok(), "{}", place.display());
    }
    assert!(Recovery::put_aside(folder.path(), &SceneName::new("/a/Door.bsn", None)).is_err());
    Ok(())
}

#[test]
fn what_is_no_scene_file_is_refused() -> Outcome {
    let folder = tempdir()?;
    let root = ProjectRoot::open(folder.path())?;
    fs::create_dir_all(folder.path().join("sub"))?;
    let sub = root.resolve("sub")?;
    assert!(matches!(read(&sub), Err(ReadError::NotAFile(_))));
    let path = ProjectRoot::open(folder.path())?.resolve("a.bsn")?;
    assert!(matches!(read(&path), Err(ReadError::System { .. })));
    fs::write(path.absolute(), b"#A\n\xff")?;
    assert!(matches!(
        read(&path),
        Err(ReadError::NotText { line: 2, .. })
    ));
    fs::File::create(path.absolute())?.set_len((16 << 20) + 1)?;
    assert!(matches!(read(&path), Err(ReadError::TooLarge(_))));
    Ok(())
}
