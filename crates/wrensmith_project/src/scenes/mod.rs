// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scenes of a game, which are its `.bsn` files, and the models that can stand in them.
//!
//! Bevy looks for the files of a game in the folder `assets` beside its `Cargo.toml`, and names
//! them from there: <https://docs.rs/bevy/0.20.1/bevy/asset/struct.AssetPlugin.html>.

mod file;

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::look::budget::{Budget, TIME};
use crate::look::read::is_folder;
use wrensmith_place::ProjectRoot;

pub use file::{HiddenOrLocked, SceneFile, WayToThing};

/// The folder of a game with its scenes, models, pictures and sounds.
pub const ASSETS: &str = "assets";

/// The ending of the name of a scene, without the dot.
pub const ENDING: &str = "bsn";

/// The endings of the name of a model that Bevy reads, without the dot. It knows them only in small letters.
const MODELS: [&str; 2] = ["glb", "gltf"];

/// The scenes and models of a game.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    /// The files, seen from the folder of the game and in the order of their names.
    pub scenes: Vec<PathBuf>,
    /// The same for the models.
    pub models: Vec<PathBuf>,
    /// Whether something could not be read, so that a file can be missing.
    pub incomplete: bool,
    /// Why it stopped before the end, so that a file can be missing too.
    pub stopped: Option<Stopped>,
}

/// Why a look for the files of a game stopped. Nothing is wrong with them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stopped {
    /// The time was over, on a busy computer or a slow disk. More time can help.
    TookTooLong,
    /// There is more than anyone looks at.
    TooMuch,
}

/// Finds the scenes and models of a game in the folder with its `Cargo.toml`.
///
/// It reads folders and no files, and stops after ten seconds, so call it in a background task.
/// A folder that two links lead to counts once. Files and folders whose names begin with a dot are
/// left out, because editors keep their own copies there.
#[must_use]
pub fn find(game: &ProjectRoot) -> Found {
    find_while(game, TIME, &|| true).unwrap_or_default()
}

/// Finds the same as [`find`], and stops after this time. It returns nothing when it ended because `goes_on` said no.
#[must_use]
pub fn find_while(game: &ProjectRoot, time: Duration, goes_on: &dyn Fn() -> bool) -> Option<Found> {
    let budget = Budget::new(time, goes_on);
    let mut found = Found::default();
    let mut seen = BTreeSet::new();
    let mut waiting = vec![PathBuf::from(ASSETS)];
    while let Some(folder) = waiting.pop() {
        if !budget.step() {
            break;
        }
        let Ok(place) = game.resolve(&folder) else {
            found.incomplete = true;
            continue;
        };
        if !seen.insert(place.absolute().to_owned()) {
            continue;
        }
        let entries = match place.absolute().read_dir() {
            Ok(entries) => entries,
            // A new game has no such folder.
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(_no_access) => {
                found.incomplete = true;
                continue;
            }
        };
        for entry in entries.take_while(|_| budget.step()) {
            let Ok(entry) = entry else {
                found.incomplete = true;
                continue;
            };
            let name = entry.file_name();
            if name.as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let path = folder.join(name);
            if is_folder(game, &entry) {
                waiting.push(path);
            } else if is_scene(&path) {
                found.scenes.push(path);
            } else if is_model(&path) {
                found.models.push(path);
            }
        }
    }
    if budget.is_stopped() {
        return None;
    }
    found.stopped = if budget.is_late() {
        Some(Stopped::TookTooLong)
    } else {
        budget.is_spent().then_some(Stopped::TooMuch)
    };
    found.scenes.sort();
    found.models.sort();
    Some(found)
}

/// Says whether a file is a scene by its name.
#[must_use]
pub fn is_scene(file: &Path) -> bool {
    file.extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case(ENDING))
}

/// Whether a file has the name of a model that Bevy reads.
#[must_use]
pub fn is_model(file: &Path) -> bool {
    let ending = file.extension();
    ending.is_some_and(|ending| MODELS.iter().any(|it| ending == *it))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::{Found, Stopped, find, find_while};
    use wrensmith_place::ProjectRoot;

    fn game(files: &[&str]) -> (tempfile::TempDir, ProjectRoot) {
        let around = tempfile::tempdir().unwrap();
        for file in files {
            let file = around.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let root = ProjectRoot::open(around.path()).unwrap();
        (around, root)
    }

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        let folder = Path::new("assets");
        names.iter().map(|name| folder.join(name)).collect()
    }

    #[test]
    fn the_scenes_and_models_of_every_folder_are_found_in_their_order() {
        let (_around, root) = game(&[
            "assets/village.bsn",
            "assets/levels/deep/cave.BSN",
            "assets/levels/beach.bsn",
            "assets/models/tree.gltf",
            "assets/models/stone.glb",
            "assets/models/Loud.GLTF",
            "assets/models/tree.bin",
            "assets/.village.bsn",
            "assets/.trash/old.bsn",
            "other/elsewhere.bsn",
        ]);
        let found = find(&root);
        let scenes = paths(&["levels/beach.bsn", "levels/deep/cave.BSN", "village.bsn"]);
        assert_eq!(
            found,
            Found {
                scenes,
                models: paths(&["models/stone.glb", "models/tree.gltf"]),
                ..Found::default()
            }
        );
    }

    /// A busy computer reads each folder, only too late.
    #[test]
    fn a_look_that_ran_out_of_time_calls_nothing_unreadable() {
        let (_around, root) = game(&["assets/village.bsn"]);
        let found = find_while(&root, Duration::ZERO, &|| true).unwrap();
        assert_eq!(found.stopped, Some(Stopped::TookTooLong));
        assert!(!found.incomplete);
        let found = find_while(&root, Duration::MAX, &|| true).unwrap();
        assert_eq!((found.stopped, found.scenes.len()), (None, 1));
        assert_eq!(find_while(&root, Duration::MAX, &|| false), None);
    }

    #[test]
    fn a_game_without_assets_has_no_scenes() {
        let (_around, root) = game(&["Cargo.toml"]);
        assert_eq!(find(&root), Found::default());
    }

    #[cfg(unix)]
    #[test]
    fn links_lead_to_no_circle_and_not_out_of_the_project() {
        use std::os::unix::fs::symlink;
        let (around, root) = game(&["assets/a/one.bsn", "assets/b/two.bsn"]);
        let assets = around.path().join("assets");
        symlink(assets.join("b"), assets.join("a/to-b")).unwrap();
        symlink(assets.join("a"), assets.join("b/to-a")).unwrap();
        assert_eq!(find(&root).scenes.len(), 2);
        assert!(!find(&root).incomplete);
        let elsewhere = tempfile::tempdir().unwrap();
        fs::write(elsewhere.path().join("secret.bsn"), "").unwrap();
        symlink(elsewhere.path(), assets.join("out")).unwrap();
        let found = find(&root);
        assert_eq!(found.scenes.len(), 2);
        assert!(found.incomplete, "a folder was left out");
    }
}
