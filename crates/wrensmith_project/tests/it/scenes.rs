// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes that stay closed because they ended the 3D view (Q-19).

use std::path::Path;

use wrensmith_project::scenes::{AssetsLook, AssetsView, HiddenOrLocked, PictureSize, SceneFile};
use wrensmith_project::{Build, Folders};

use crate::Outcome;

#[test]
fn a_scene_stays_closed_until_it_may_open_again() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let file = SceneFile::new(&folders);
    let (herd, flock) = (Path::new("/games/herd"), Path::new("/games/flock"));
    assert!(file.left_closed(herd)?.is_empty());
    for scene in ["assets/a.bsn", "assets/b.bsn", "assets/a.bsn"] {
        file.leave_closed(herd, scene, true)?;
    }
    file.leave_closed(flock, "assets/c.bsn", true)?;
    // Another start of the app reads the same.
    let file = SceneFile::new(&folders);
    let names = |game| -> Result<Vec<String>, Box<dyn std::error::Error>> {
        Ok(file.left_closed(game)?.into_iter().collect())
    };
    assert_eq!(names(herd)?, ["assets/a.bsn", "assets/b.bsn"]);
    file.leave_closed(herd, "assets/a.bsn", false)?;
    file.leave_closed(flock, "assets/c.bsn", false)?;
    assert_eq!(names(herd)?, ["assets/b.bsn"]);
    assert_eq!(names(flock)?, Vec::<String>::new());
    Ok(())
}

#[test]
fn what_is_hidden_or_locked_is_remembered_beside_the_closed_scenes() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (file, herd) = (SceneFile::new(&folders), Path::new("/games/herd"));
    let things = HiddenOrLocked {
        hidden: vec![vec![(0, "House".to_owned()), (2, String::new())]],
        locked: vec![vec![(3, "Ground \"old\"".to_owned())]],
    };
    let none = HiddenOrLocked::default();
    file.leave_closed(herd, "assets/a.bsn", true)?;
    for scene in ["assets/a.bsn", "assets/b.bsn"] {
        file.keep_hidden_or_locked(herd, scene, &things)?;
    }
    file.leave_closed(herd, "assets/a.bsn", false)?;
    file.keep_hidden_or_locked(herd, "assets/b.bsn", &none)?;
    let all: Vec<_> = file.hidden_or_locked(herd)?.into_iter().collect();
    assert_eq!(all, [("assets/a.bsn".to_owned(), things)]);
    file.keep_hidden_or_locked(herd, "assets/a.bsn", &none)?;
    let text = std::fs::read_to_string(folders.data().join("scenes.toml"))?;
    assert!(!text.contains("herd"), "{text}");
    Ok(())
}

#[test]
fn the_panel_with_the_files_comes_back_as_it_was_left() -> Outcome {
    let around = tempfile::tempdir()?;
    let folders = Folders::inside(around.path(), Build::Release);
    let (file, herd) = (SceneFile::new(&folders), Path::new("/games/herd"));
    assert_eq!(file.assets_view(herd)?, None);
    let view = AssetsView {
        folder: "creatures/\"old\"".to_owned(),
        open: [String::new(), "creatures".to_owned()].into(),
        look: AssetsLook::Compact,
        size: PictureSize::Large,
    };
    file.keep_assets_view(herd, &view)?;
    assert_eq!(file.assets_view(herd)?, Some(view.clone()));
    // A look that this version does not know is no reason to lose the rest.
    let path = folders.data().join("scenes.toml");
    let text = std::fs::read_to_string(&path)?;
    std::fs::write(&path, text.replace("\"compact\"", "\"cubes\""))?;
    let look = AssetsLook::Pictures;
    assert_eq!(file.assets_view(herd)?, Some(AssetsView { look, ..view }));
    Ok(())
}
