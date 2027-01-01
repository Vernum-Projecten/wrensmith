// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The models and scenes of the project that can stand in a scene.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gpui_kit::SharedString;
use gpui_kit::assets::IconName;
use wrensmith_link::message::{PathInProject, SceneText};
use wrensmith_project::{Foreign, ProjectRoot, scenes, shapes};
use wrensmith_scene::{Document, file, is_name};

use super::things::Ground;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Model,
    Scene,
}

/// One file that a person can add.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct File {
    /// Seen from the folder `assets`, as a scene names it.
    path: String,
    kind: Kind,
}

/// What a look at the disk found.
#[derive(Debug, Default)]
pub(super) struct Files {
    pub(super) all: Vec<File>,
    /// Something could not be read, so a file can be missing.
    pub(super) is_incomplete: bool,
}

/// Finds what can stand in this scene, which is every model and every other scene. Call it in a background task.
pub(super) fn find(game: &Path, scene: &PathInProject) -> Files {
    let Ok(game) = ProjectRoot::open(game) else {
        return Files {
            is_incomplete: true,
            ..Files::default()
        };
    };
    let found = scenes::find(&game);
    let of = |paths: Vec<PathBuf>, kind| {
        let paths = paths.into_iter().filter_map(|path| {
            let path = PathInProject::new(&game.resolve(path).ok()?).ok()?;
            // A scene inside itself has no end.
            (path != *scene).then(|| File::new(&path, kind))?
        });
        paths.collect::<Vec<_>>()
    };
    let mut all = of(found.models, Kind::Model);
    all.extend(of(found.scenes, Kind::Scene));
    Files {
        all,
        is_incomplete: found.incomplete,
    }
}

/// Whether the file of the first scene leads to the other one, however many scenes are between them. Call it on a thread of
/// its own.
fn leads_to(game: &ProjectRoot, first: &str, scene: &PathInProject) -> bool {
    let mut seen = BTreeSet::new();
    let mut waiting = vec![first.to_owned()];
    while let Some(path) = waiting.pop() {
        // One that is missing or cannot be read leads nowhere.
        let Ok(place) = game.resolve(format!("{}/{path}", scenes::ASSETS)) else {
            continue;
        };
        let Ok(name) = PathInProject::new(&place) else {
            continue;
        };
        if name == *scene {
            return true;
        }
        if !seen.insert(name) {
            continue;
        }
        let text = file::read(&place).ok();
        if let Some(document) = text.and_then(|text| Document::read(&text).ok()) {
            waiting.extend(document.other_scenes());
        }
    }
    false
}

impl File {
    /// Whether this is a scene that has the other one in it. Bevy reads no scene that is inside itself. Call it on a
    /// thread of its own.
    pub(super) fn has_in_it(&self, game: &Path, scene: &PathInProject) -> bool {
        self.kind == Kind::Scene
            && ProjectRoot::open(game).is_ok_and(|game| leads_to(&game, &self.path, scene))
    }

    fn new(path: &PathInProject, kind: Kind) -> Option<Self> {
        let path = path.as_str().strip_prefix(scenes::ASSETS)?;
        let path = path.strip_prefix('/')?;
        // Bevy reads what stands behind `#` as a part of the file. The shapes have a group of their own.
        let can_be_named = !path.contains(['#', '"']) && path != shapes::FILE_IN_ASSETS;
        can_be_named.then(|| Self {
            path: path.to_owned(),
            kind,
        })
    }

    /// Returns the path, which also tells two files with one name apart.
    pub(super) fn label(&self) -> SharedString {
        Foreign::<String>::from(self.path.as_str())
            .to_string()
            .into()
    }

    pub(super) const fn icon(&self) -> IconName {
        match self.kind {
            Kind::Model => IconName::Box,
            Kind::Scene => IconName::Clapperboard,
        }
    }

    /// Writes a thing with this file in it, as in a scene file.
    pub(super) fn written(&self, on: Ground) -> SceneText {
        let (name, place, path) = (self.name(), on.written(0., ""), &self.path);
        let text = match self.kind {
            Kind::Model => format!(
                "#{name} bevy_world_serialization::components::WorldAssetRoot(\"{path}#Scene0\") {place}"
            ),
            Kind::Scene => format!(":\"{path}\" #{name} {place}"),
        };
        text.into()
    }

    /// Names the thing after the file. A name in a scene is one word.
    fn name(&self) -> String {
        let file = self.path.rsplit('/').next().unwrap_or_default();
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let fits = |letter: &char| is_name(&format!("_{letter}"));
        let name: String = stem
            .chars()
            .map(|letter| if fits(&letter) { letter } else { '_' })
            .collect();
        if is_name(&name) {
            name
        } else {
            format!("_{name}")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use wrensmith_link::message::PathInProject;

    use super::{File, Ground, find};

    /// The game would show nothing of the first scene.
    #[test]
    fn a_scene_knows_which_ones_are_in_it_also_behind_others() {
        let around = tempfile::tempdir().unwrap();
        let assets = around.path().join("assets");
        fs::create_dir_all(assets.join("levels")).unwrap();
        for (file, text) in [
            ("island.bsn", ""),
            (
                "levels/town.bsn",
                "#Town Children [ #House :\"levels/house.bsn\" ]",
            ),
            ("levels/house.bsn", ":\"island.bsn\" #Garden"),
            // These two have each other, and not the island.
            ("one.bsn", ":\"two.bsn\" #One"),
            ("two.bsn", ":\"one.bsn\" #Two -- :\"gone.bsn\" #Gone"),
        ] {
            fs::write(assets.join(file), text).unwrap();
        }
        let scene = PathInProject::try_from("assets/island.bsn".to_owned()).unwrap();
        let found = find(around.path(), &scene).all.into_iter();
        let has = found.filter(|file| file.has_in_it(around.path(), &scene));
        assert_eq!(
            has.map(|file| file.path).collect::<Vec<_>>(),
            ["levels/house.bsn", "levels/town.bsn"]
        );
    }

    #[test]
    fn every_model_and_every_other_scene_can_be_added() {
        let around = tempfile::tempdir().unwrap();
        for file in [
            "models/shapes.gltf",
            "models/2nd rock-large.glb",
            "levels/tree.bsn",
            "island.bsn",
            "odd#name.bsn",
        ] {
            let file = around.path().join("assets").join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let scene = PathInProject::try_from("assets/island.bsn".to_owned()).unwrap();
        let found = find(around.path(), &scene);
        assert!(!found.is_incomplete);
        let written = |file: &File| file.written(Ground::default()).into_string();
        let place = "bevy_transform::components::transform::Transform \
                     { translation: glam::Vec3 { x: 0.0, y: 0.0, z: 0.0 } }";
        assert_eq!(
            found.all.iter().map(written).collect::<Vec<_>>(),
            [
                format!(
                    "#_2nd_rock_large bevy_world_serialization::components::WorldAssetRoot\
                     (\"models/2nd rock-large.glb#Scene0\") {place}"
                ),
                format!(":\"levels/tree.bsn\" #tree {place}"),
            ]
        );
    }
}
