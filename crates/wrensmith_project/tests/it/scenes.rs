// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes that stay closed because they ended the 3D view (Q-19).

use std::path::Path;

use wrensmith_project::scenes::SceneFile;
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
