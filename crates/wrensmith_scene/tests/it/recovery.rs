// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene after a crash (SAV-3, SAV-7).

use std::fs;

use proptest::prelude::*;
use tempfile::tempdir;
use wrensmith_project::{Build, Folders, ProjectRoot};
use wrensmith_scene::file::{Look, RecoverError, Recovery, look};
use wrensmith_scene::{Edit, OpenScene, Place};

use crate::{Outcome, named, paste, run, set};

const FILE: &str = "/games/village/assets/Old Town.bsn";

fn edited() -> OpenScene {
    let mut scene = OpenScene::from_file("#A Size(1) // one\n--\n#B\n").unwrap();
    let (a, b) = (named(&scene, "A"), named(&scene, "B"));
    run(&mut scene, set(a, "Size", "0", "2")).unwrap();
    run(&mut scene, Edit::Remove { things: vec![b] }).unwrap();
    run(
        &mut scene,
        paste(Place::Before(a), "#C\nChildren [\n    #D\n]"),
    )
    .unwrap();
    scene.undo().unwrap();
    scene
}

#[test]
fn a_scene_comes_back_with_its_list_of_undo() -> Outcome {
    let folder = tempdir()?;
    let recovery = Recovery::folder(&Folders::inside(folder.path(), Build::Development));
    assert_eq!(Recovery::left_behind(&recovery)?.len(), 0);
    let mut scene = edited();
    Recovery::of(&scene, FILE).save(&recovery)?;
    let files = Recovery::left_behind(&recovery)?;
    assert_eq!(files.len(), 1);
    assert!(Recovery::find(&recovery, "/games/other.bsn")?.is_none());
    let mut back = Recovery::find(&recovery, FILE)?.ok_or("it is there")?;
    assert_eq!(back.file, FILE);
    assert!(!back.lost_steps);
    assert!(back.scene.has_unsaved_edits());
    let steps: Vec<_> = scene.steps().collect();
    assert_eq!(back.scene.steps().collect::<Vec<_>>(), steps);
    for _ in 0..3 {
        assert_eq!(back.scene.document().write(), scene.document().write());
        assert_eq!(
            back.scene.document().all_things(),
            scene.document().all_things()
        );
        assert_eq!(back.scene.redo()?, scene.redo()?);
    }
    back.scene.go_to(None)?;
    assert_eq!(back.scene.document().write(), "#A Size(1) // one\n--\n#B\n");
    assert!(!back.scene.has_unsaved_edits());
    // It still knows what the file had, so a change outside is noticed.
    let path = ProjectRoot::open(folder.path())?.resolve("a.bsn")?;
    fs::write(path.absolute(), "#A Size(1) // one\n--\n#B\n")?;
    assert_eq!(look(&path, &back.scene.known())?, Look::Same);
    // The data of one scene does not come back as another.
    let other = Recovery::of(&scene, "/games/other.bsn");
    fs::write(&files[0], other.bytes())?;
    assert!(matches!(
        Recovery::find(&recovery, FILE),
        Err(RecoverError::Damaged)
    ));
    Recovery::forget(&recovery, FILE)?;
    Recovery::forget(&recovery, FILE)?;
    assert_eq!(Recovery::left_behind(&recovery)?.len(), 0);
    Ok(())
}

#[test]
fn scenes_with_the_same_name_have_their_own_file() -> Outcome {
    let folder = tempdir()?;
    let recovery = Recovery::folder(&Folders::inside(folder.path(), Build::Development));
    for file in ["/a/Main.bsn", "/b/Main.bsn", "C:\\c\\..\u{202e}.bsn"] {
        Recovery::of(&edited(), file).save(&recovery)?;
    }
    assert_eq!(Recovery::left_behind(&recovery)?.len(), 3);
    Ok(())
}

/// Files from this version stay in the tests, so that a later one still opens them.
#[test]
fn the_first_version_of_the_form_is_still_read() -> Outcome {
    let kept = include_bytes!("../recovery/version-1.recovery");
    let back = Recovery::open(kept)?;
    assert!(!back.lost_steps);
    assert_eq!(back.scene.document().write(), edited().document().write());
    assert_eq!(back.scene.steps().count(), 3);
    Ok(())
}

#[test]
fn data_from_a_newer_version_is_refused() {
    let mut bytes = Recovery::of(&edited(), FILE).bytes().to_vec();
    bytes[8] = 2;
    assert!(matches!(
        Recovery::open(&bytes),
        Err(RecoverError::Newer(2))
    ));
}

proptest! {
    /// The sum at the start finds every damage.
    #[test]
    fn damaged_data_is_refused(at: prop::sample::Index, by in 1_u8.., short: bool) {
        let mut bytes = Recovery::of(&edited(), FILE).bytes().to_vec();
        let at = at.index(bytes.len());
        if short {
            bytes.truncate(at);
        } else {
            bytes[at] ^= by;
        }
        prop_assert!(Recovery::open(&bytes).is_err());
    }
}
