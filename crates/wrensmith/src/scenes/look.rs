// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks for the scenes on the disk, again and again while somebody can see the list.
//!
//! It reads only the names in the folders.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use async_channel::Receiver;
use gpui_kit::App;
use wrensmith_link::message::PathInProject;
use wrensmith_project::{ProjectRoot, scenes};

use crate::tasks::Look;

/// What one look at the disk found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Found {
    pub(super) scenes: Vec<PathInProject>,
    /// Something could not be read, so a scene can be missing.
    pub(super) is_incomplete: bool,
    /// The look stopped before its end, because the disk was slow or there was too much.
    pub(super) is_cut_off: bool,
}

/// Looks into the folder of a game now, and tells each time when something is different.
pub(super) fn begin(folder: PathBuf, cx: &App) -> (Look, Receiver<Found>) {
    let find = move |last: Option<&Found>| find(&folder, last);
    Look::begin("scenes", find, |found| found.is_cut_off, cx)
}

fn find(folder: &Path, last: Option<&Found>) -> Found {
    let Ok(game) = ProjectRoot::open(folder) else {
        return Found {
            scenes: Vec::new(),
            is_incomplete: true,
            is_cut_off: false,
        };
    };
    let found = scenes::find(&game);
    let count = found.scenes.len();
    let mut scenes: Vec<_> = found
        .scenes
        .into_iter()
        // The engine cannot be asked for a name that is no text.
        .filter_map(|scene| PathInProject::new(&game.resolve(scene).ok()?).ok())
        .collect();
    let is_incomplete = found.incomplete || scenes.len() < count;
    if found.cut_short
        && let Some(last) = last
    {
        keep(&mut scenes, &last.scenes, &game);
    }
    Found {
        scenes,
        is_incomplete,
        is_cut_off: found.cut_short,
    }
}

/// Adds the scenes that an earlier look found and this one did not get to, when they are still there.
fn keep(scenes: &mut Vec<PathInProject>, earlier: &[PathInProject], game: &ProjectRoot) {
    let is_there = |scene: &PathInProject| {
        let file = scene.resolve(game);
        file.is_ok_and(|file| file.absolute().is_file())
    };
    let found: BTreeSet<_> = scenes.iter().cloned().collect();
    let left = earlier.iter().filter(|scene| !found.contains(*scene));
    scenes.extend(left.filter(|scene| is_there(scene)).cloned());
    scenes.sort();
}

#[cfg(test)]
mod tests {
    use std::fs;

    use wrensmith_project::ProjectRoot;

    use super::{find, keep};

    #[test]
    fn a_look_that_was_cut_short_keeps_what_is_still_there() {
        let around = tempfile::tempdir().unwrap();
        let assets = around.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        for name in ["a.bsn", "b.bsn", "gone.bsn"] {
            fs::write(assets.join(name), "").unwrap();
        }
        let before = find(around.path(), None);
        fs::remove_file(assets.join("gone.bsn")).unwrap();
        let game = ProjectRoot::open(around.path()).unwrap();
        let mut scenes = before.scenes.iter().skip(1).take(1).cloned().collect();
        keep(&mut scenes, &before.scenes, &game);
        assert_eq!(scenes, before.scenes[..2]);
    }
}
