// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps a scene from coming into itself, also through others. Bevy shows nothing of such a scene.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use wrensmith_link::Trouble;
use wrensmith_link::message::{PathInProject, ReasonCode, Refusal, Text};
use wrensmith_project::{ProjectRoot, scenes};
use wrensmith_scene::{Document, file};

use crate::open::Scenes;

/// The scenes of a project, and which others each of them starts from.
pub(super) struct Uses {
    project: ProjectRoot,
    /// Those that are open, as they are now. A file can be older.
    open: BTreeMap<PathInProject, BTreeSet<String>>,
}

/// Two scenes that are inside each other, perhaps through others.
#[derive(Debug)]
pub(super) struct Circle {
    /// The one that has the other in it again.
    pub(super) holder: PathInProject,
    pub(super) held: PathInProject,
    /// The other scene through which it comes, and its file as it is written.
    pub(super) through: (PathInProject, String),
}

/// What is left to look at in a scene.
struct Around {
    scene: PathInProject,
    inside: Vec<PathInProject>,
}

impl Uses {
    pub(super) fn new(project: ProjectRoot, scenes: &Scenes) -> Self {
        let open = scenes.iter().map(|opened| {
            let inside = opened.scene.document().other_scenes();
            (opened.path.clone(), inside)
        });
        Self {
            project,
            open: open.collect(),
        }
    }

    /// Refuses these other scenes in a scene when one is inside itself then. It reads files, so call it on a thread
    /// for that.
    pub(super) fn check(
        &self,
        scene: &PathInProject,
        new: &BTreeSet<String>,
    ) -> Result<(), Refusal> {
        let circle = self.circle(scene, new);
        circle.map_or(Ok(()), |circle| Err(refuse(&circle.held)))
    }

    /// Whether no open scene has another one in it.
    pub(super) fn is_empty(&self) -> bool {
        self.open.values().all(BTreeSet::is_empty)
    }

    /// Finds the open scenes that a game shows nothing of, because they lead to a circle. It reads files too.
    pub(super) fn circles(&self) -> Vec<(PathInProject, Circle)> {
        let open = self.open.iter();
        open.filter_map(|(scene, inside)| Some((scene.clone(), self.circle(scene, inside)?)))
            .collect()
    }

    /// Finds the first circle in a scene with these other scenes in it.
    fn circle(&self, scene: &PathInProject, inside: &BTreeSet<String>) -> Option<Circle> {
        let mut done = BTreeSet::new();
        inside.iter().find_map(|file| {
            let other = self.find([file]).pop()?;
            let (holder, held) = self.circle_through(scene, other.clone(), &mut done)?;
            Some(Circle {
                holder,
                held,
                through: (other, file.clone()),
            })
        })
    }

    /// Returns the scene that closes a circle, and the one that it has in it again.
    fn circle_through(
        &self,
        scene: &PathInProject,
        other: PathInProject,
        done: &mut BTreeSet<PathInProject>,
    ) -> Option<(PathInProject, PathInProject)> {
        let mut around = vec![Around {
            scene: scene.clone(),
            inside: vec![other],
        }];
        while let Some(last) = around.last_mut() {
            let Some(next) = last.inside.pop() else {
                done.extend(around.pop().map(|it| it.scene));
                continue;
            };
            let holder = last.scene.clone();
            if around.iter().any(|it| it.scene == next) {
                return Some((holder, next));
            }
            if !done.contains(&next) {
                let inside = self.inside(&next);
                around.push(Around {
                    scene: next,
                    inside,
                });
            }
        }
        None
    }

    /// A file that is missing or is no scene has nothing in it.
    fn inside(&self, scene: &PathInProject) -> Vec<PathInProject> {
        if let Some(inside) = self.open.get(scene) {
            return self.find(inside);
        }
        let text = scene.resolve(&self.project).ok();
        let text = text.and_then(|place| file::read(&place).ok());
        let document = text.and_then(|text| Document::read(&text).ok());
        let inside = document.map(|document| document.other_scenes());
        self.find(inside.into_iter().flatten())
    }

    fn find(&self, files: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<PathInProject> {
        let places = files.into_iter().filter_map(|file| {
            let place = self.project.resolve(without_ways_back(file.as_ref())?);
            PathInProject::new(&place.ok()?).ok()
        });
        places.collect()
    }
}

/// Returns the place of a file as Bevy reads it. A path can go back with `..`, and not out of the folder.
fn without_ways_back(file: &str) -> Option<PathBuf> {
    let mut place = PathBuf::from(scenes::ASSETS);
    let mut depth = 0_usize;
    for name in Path::new(file).components() {
        match name {
            Component::Normal(name) => {
                place.push(name);
                depth = depth.saturating_add(1);
            }
            Component::ParentDir => {
                depth = depth.checked_sub(1)?;
                place.pop();
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(place)
}

fn refuse(scene: &PathInProject) -> Refusal {
    let name = scene.as_str();
    let text =
        format!("The scene {name} would be inside itself, and a game shows nothing of it then.");
    let trouble = Trouble::new(ReasonCode::SceneInItself, text).with(name);
    Refusal::EditRefused {
        edit: 0,
        problem: Text::shortened(&trouble.text),
        line: None,
        reason: Some(trouble.into_reason()),
    }
}
