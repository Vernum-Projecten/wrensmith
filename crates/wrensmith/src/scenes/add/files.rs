// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The models and scenes of the project that can stand in a scene.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, SharedString};
use wrensmith_link::message::{PathInProject, SceneText};
use wrensmith_project::scenes::IsThere;
use wrensmith_project::{Foreign, ProjectRoot, scenes, shapes};
use wrensmith_scene::is_name;

use super::super::look::{Missing, Patience};
use super::things::Ground;
use crate::kinds;
use crate::language::Text;
use crate::tasks;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Kind {
    Model,
    Scene,
}

/// One file that a person can add.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct File {
    /// Seen from the folder `assets`, as a scene names it.
    path: String,
    kind: Kind,
}

/// What a look at the disk found.
#[derive(Clone, Debug, Default)]
pub(super) struct Files {
    pub(super) all: Vec<File>,
    pub(super) missing: Option<Missing>,
}

/// The files of a game for one scene, as far as the app knows them.
pub(super) struct Shelf {
    game: Option<PathBuf>,
    scene: PathInProject,
    /// Nothing before the first look ended. Another look leaves it here until its own end.
    pub(super) found: Option<Files>,
    pub(super) patience: Patience,
    pub(super) looks: bool,
    /// What a screen reader hears, once the person asked for another look.
    pub(super) news: Option<Text>,
    /// A look ends with this, because nobody waits for it any more.
    is_open: Arc<()>,
}

impl Shelf {
    pub(super) fn new(game: Option<PathBuf>, scene: PathInProject) -> Self {
        Self {
            game,
            scene,
            found: None,
            patience: Patience::default(),
            looks: false,
            news: None,
            is_open: Arc::default(),
        }
    }

    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.game.clone().filter(|_| !self.looks) else {
            return;
        };
        self.looks = true;
        self.news = self.found.is_some().then(|| Text::new("add.looks"));
        cx.notify();
        let (scene, before) = (self.scene.clone(), self.found.clone());
        let (mut patience, is_open) = (self.patience, Arc::downgrade(&self.is_open));
        let look = move || {
            let goes_on = || is_open.strong_count() > 0;
            let found = find(&game, &scene, before, &mut patience, &goes_on);
            (found, patience)
        };
        let look = tasks::on_own_thread("files to add", look, cx);
        cx.spawn(async move |this, cx| {
            let (found, patience) = look.await;
            // Fails when the list closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.looks = false;
                this.patience = patience;
                this.news = this.news.map(|_| about(found.missing));
                this.found = Some(found);
                cx.notify();
            }));
        })
        .detach();
    }
}

/// Says what a look found out about the files.
pub(crate) const fn about(missing: Option<Missing>) -> Text {
    match missing {
        None => Text::new("add.complete"),
        Some(Missing::TookTooLong { .. }) => Text::new("add.too_long"),
        Some(Missing::TooMuch) => Text::new("add.too_much"),
        Some(Missing::NotRead) => Text::new("add.incomplete"),
    }
}

/// Finds what can stand in this scene, which is every model and every other scene.
fn find(
    game: &Path,
    scene: &PathInProject,
    before: Option<Files>,
    patience: &mut Patience,
    goes_on: &dyn Fn() -> bool,
) -> Files {
    let before = before.unwrap_or_default();
    let Ok(game) = ProjectRoot::open(game) else {
        return Files {
            missing: Some(Missing::NotRead),
            ..before
        };
    };
    let Some(found) = scenes::find_while(&game, patience.time(), goes_on) else {
        // Nobody hears this answer.
        return before;
    };
    let missing = patience.judge(found.stopped, found.incomplete);
    let of = |paths: Vec<PathBuf>, kind| {
        let paths = paths.into_iter().filter_map(|path| {
            let path = PathInProject::new(&game.resolve(path).ok()?).ok()?;
            // A scene inside itself has no end.
            (path != *scene).then(|| File::new(&path, kind))?
        });
        paths.collect::<Vec<_>>()
    };
    let mut new = of(found.models, Kind::Model);
    new.extend(of(found.scenes, Kind::Scene));
    // The files of before keep their places, because the person can have chosen one of them.
    let mut all = before.all;
    let found: BTreeSet<_> = new.iter().cloned().collect();
    let is_whole = missing.is_none();
    all.retain(|file| found.contains(file) || (!is_whole && file.is_in(&game)));
    let known: BTreeSet<_> = all.iter().cloned().collect();
    all.extend(new.into_iter().filter(|file| !known.contains(file)));
    Files { all, missing }
}

impl File {
    fn new(path: &PathInProject, kind: Kind) -> Option<Self> {
        let path = scenes::path_in_assets(Path::new(path.as_str()))?;
        // The shapes have a group of their own.
        (path != shapes::FILE_IN_ASSETS).then_some(Self { path, kind })
    }

    /// Returns a file that somebody added before, when it is still there and can come into this scene.
    pub(super) fn there(path: &str, scene: &PathInProject, game: &ProjectRoot) -> Option<Self> {
        let whole = game.resolve(Path::new(scenes::ASSETS).join(path)).ok()?;
        let whole = PathInProject::new(&whole).ok()?;
        let is_scene = Path::new(path).extension().is_some_and(|it| it == "bsn");
        let kind = if is_scene { Kind::Scene } else { Kind::Model };
        let file = (whole != *scene).then(|| Self::new(&whole, kind))??;
        file.is_in(game).then_some(file)
    }

    pub(super) fn path(&self) -> &str {
        &self.path
    }

    /// Returns where it is, seen from the project.
    pub(super) fn in_project(&self) -> Option<PathInProject> {
        PathInProject::try_from(format!("{}/{}", scenes::ASSETS, self.path)).ok()
    }

    /// Whether it is still on the disk.
    fn is_in(&self, game: &ProjectRoot) -> bool {
        scenes::are_there(game, [self.path.as_str()]) == [IsThere::Yes]
    }

    pub(super) const fn is_model(&self) -> bool {
        matches!(self.kind, Kind::Model)
    }

    pub(super) fn is_at(&self, path: &str) -> bool {
        self.path == path
    }

    /// Writes the value for one thing in this file, such as a mesh.
    pub(super) fn with(&self, label: &str) -> SceneText {
        format!("\"{}{label}\"", self.path).into()
    }

    /// Returns the path, which also tells two files with one name apart.
    pub(super) fn label(&self) -> SharedString {
        Foreign::<String>::from(self.path.as_str())
            .to_string()
            .into()
    }

    /// Returns the name of the file without its folder and its ending, for a place with little room.
    pub(super) fn short_label(&self) -> SharedString {
        let stem = Path::new(&self.path).file_stem().unwrap_or_default();
        let stem = Foreign::<String>::from(&*stem.to_string_lossy());
        stem.to_string().into()
    }

    /// Returns its kind in the lists of the app.
    pub(super) const fn sign(&self) -> kinds::Kind {
        match self.kind {
            Kind::Model => kinds::Kind::Model,
            Kind::Scene => kinds::Kind::Scene,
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
    use std::time::Duration;

    use wrensmith_link::message::PathInProject;

    use super::{File, Files, Ground, Missing, Patience, find};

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
        let found = find(
            around.path(),
            &scene,
            None,
            &mut Patience::default(),
            &|| true,
        );
        assert_eq!(found.missing, None);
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

    /// A person can have chosen one of the files while another look runs.
    #[test]
    fn a_look_that_took_too_long_takes_no_file_away_and_moves_none() {
        let around = tempfile::tempdir().unwrap();
        fs::create_dir_all(around.path().join("assets")).unwrap();
        for file in ["a.glb", "b.glb"] {
            fs::write(around.path().join("assets").join(file), "").unwrap();
        }
        let scene = PathInProject::try_from("assets/island.bsn".to_owned()).unwrap();
        let mut patience = Patience::default();
        patience.first = Duration::ZERO;
        let file = |name| {
            let path = PathInProject::try_from(format!("assets/{name}")).unwrap();
            File::new(&path, super::Kind::Model).unwrap()
        };
        let before = Files {
            all: vec![file("gone.glb"), file("b.glb")],
            missing: None,
        };
        let mut look = |before| find(around.path(), &scene, Some(before), &mut patience, &|| true);
        let found = look(before);
        assert_eq!(found.missing, Some(Missing::TookTooLong { looks: 1 }));
        assert_eq!(found.all, [file("b.glb")]);
        patience.first = Duration::from_secs(60);
        let found = find(around.path(), &scene, Some(found), &mut patience, &|| true);
        assert_eq!(found.missing, None);
        assert_eq!(found.all, [file("b.glb"), file("a.glb")]);
    }
}
