// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! A scene after a crash (SAV-3, SAV-7).

use std::fs;

use proptest::prelude::*;
use tempfile::tempdir;
use wrensmith_project::{Build, Folders, ProjectRoot};
use wrensmith_scene::file::{Belongs, InProject, Look, RecoverError, Recovery, SceneName, look};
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
    Recovery::of(&scene, &SceneName::new(FILE, None)).save(&recovery)?;
    let files = Recovery::left_behind(&recovery)?;
    assert_eq!(files.len(), 1);
    assert!(Recovery::find(&recovery, &SceneName::new("/games/other.bsn", None))?.is_none());
    let mut back = Recovery::find(&recovery, &SceneName::new(FILE, None))?.ok_or("it is there")?;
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
    let other = Recovery::of(&scene, &SceneName::new("/games/other.bsn", None));
    fs::write(&files[0], other.bytes())?;
    assert!(matches!(
        Recovery::find(&recovery, &SceneName::new(FILE, None)),
        Err(RecoverError::Damaged)
    ));
    Recovery::forget(&recovery, &SceneName::new(FILE, None))?;
    Recovery::forget(&recovery, &SceneName::new(FILE, None))?;
    assert_eq!(Recovery::left_behind(&recovery)?.len(), 0);
    Ok(())
}

#[test]
fn scenes_with_the_same_name_have_their_own_file() -> Outcome {
    let folder = tempdir()?;
    let recovery = Recovery::folder(&Folders::inside(folder.path(), Build::Development));
    for file in ["/a/Main.bsn", "/b/Main.bsn", "C:\\c\\..\u{202e}.bsn"] {
        Recovery::of(&edited(), &SceneName::new(file, None)).save(&recovery)?;
    }
    assert_eq!(Recovery::left_behind(&recovery)?.len(), 3);
    Ok(())
}

/// Another project can come into the same place, and the old one can come back.
#[test]
fn each_project_at_one_place_has_its_own_data() -> Outcome {
    let folder = tempdir()?;
    let of = |project: Option<&str>| {
        let own = project.map(|project| InProject {
            project: project.to_owned(),
            path: "a.bsn".to_owned(),
        });
        SceneName::new(FILE, own)
    };
    let (one, two, unknown) = (of(Some("1")), of(Some("2")), of(None));
    Recovery::of(&edited(), &one).save(folder.path())?;
    assert_eq!(Recovery::claim(folder.path(), &one)?, Some(Belongs::Surely));
    for other in [&two, &unknown] {
        assert_eq!(Recovery::claim(folder.path(), other)?, None);
        assert!(Recovery::find(folder.path(), other)?.is_none());
        Recovery::forget(folder.path(), other)?;
    }
    let [file] = &Recovery::left_behind(folder.path())?[..] else {
        return Err("one file".into());
    };
    let belongs = [&one, &two, &unknown].map(|name| name.belongs(file));
    assert_eq!(belongs, [Some(Belongs::Surely), None, None]);

    // Whoever comes first gets what has no project.
    Recovery::of(&edited(), &unknown).save(folder.path())?;
    let found = Recovery::claim(folder.path(), &unknown)?;
    assert_eq!(found, Some(Belongs::Perhaps));
    assert_eq!(Recovery::claim(folder.path(), &one)?, Some(Belongs::Surely));
    assert_eq!(
        Recovery::claim(folder.path(), &two)?,
        Some(Belongs::Perhaps)
    );
    assert!(Recovery::find(folder.path(), &two)?.is_some());
    assert!(Recovery::find(folder.path(), &unknown)?.is_none());
    assert_eq!(Recovery::claim(folder.path(), &two)?, Some(Belongs::Surely));
    Ok(())
}

/// A person moves the folder of a project while it has unsaved edits.
#[test]
fn data_goes_along_with_a_project_that_moves() -> Outcome {
    let folder = tempdir()?;
    let of = |file: &str, project: &str| {
        let own = InProject {
            project: project.to_owned(),
            path: "assets/a.bsn".to_owned(),
        };
        SceneName::new(file, Some(own))
    };
    Recovery::of(&edited(), &of("/old/assets/a.bsn", "1")).save(folder.path())?;
    let moved = of("/new/assets/a.bsn", "1");
    let found = Recovery::claim(folder.path(), &moved)?;
    assert_eq!(found, Some(Belongs::Surely));
    assert!(Recovery::find(folder.path(), &moved)?.is_some());
    // The next one in the old place gets nothing of it.
    let next = of("/old/assets/a.bsn", "2");
    assert_eq!(Recovery::claim(folder.path(), &next)?, None);
    Ok(())
}

#[test]
fn data_from_another_version_is_refused() {
    let mut bytes = Recovery::of(&edited(), &SceneName::new(FILE, None))
        .bytes()
        .to_vec();
    bytes[8] = 3;
    assert!(matches!(
        Recovery::open(&bytes),
        Err(RecoverError::Newer(3))
    ));
    bytes[8] = 1;
    assert!(matches!(Recovery::open(&bytes), Err(RecoverError::Damaged)));
}

proptest! {
    /// The sum at the start finds every damage.
    #[test]
    fn damaged_data_is_refused(at: prop::sample::Index, by in 1_u8.., short: bool) {
        let mut bytes = Recovery::of(&edited(), &SceneName::new(FILE, None)).bytes().to_vec();
        let at = at.index(bytes.len());
        if short {
            bytes.truncate(at);
        } else {
            bytes[at] ^= by;
        }
        prop_assert!(Recovery::open(&bytes).is_err());
    }
}
