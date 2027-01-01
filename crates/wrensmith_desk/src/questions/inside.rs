// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps a scene from coming into itself, also through others. Bevy shows nothing of such a scene.

use std::collections::{BTreeMap, BTreeSet};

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
        scene: PathInProject,
        new: &BTreeSet<String>,
    ) -> Result<(), Refusal> {
        let inside = self.find(new);
        let mut around = vec![Around { scene, inside }];
        let mut done = BTreeSet::new();
        while let Some(last) = around.last_mut() {
            let Some(next) = last.inside.pop() else {
                done.extend(around.pop().map(|it| it.scene));
                continue;
            };
            if around.iter().any(|it| it.scene == next) {
                return Err(refuse(&next));
            }
            if !done.contains(&next) {
                let inside = self.inside(&next);
                around.push(Around {
                    scene: next,
                    inside,
                });
            }
        }
        Ok(())
    }

    /// A file that is missing or is no scene has nothing in it.
    fn inside(&self, scene: &PathInProject) -> Vec<PathInProject> {
        if let Some(inside) = self.open.get(scene) {
            return self.find(inside);
        }
        let text = scene.resolve(&self.project).ok();
        let text = text.and_then(|place| file::read(&place).ok());
        let document = text.and_then(|text| Document::read(&text).ok());
        document.map_or_else(Vec::new, |document| self.find(&document.other_scenes()))
    }

    fn find(&self, files: &BTreeSet<String>) -> Vec<PathInProject> {
        let places = files.iter().filter_map(|file| {
            let place = self.project.resolve(format!("{}/{file}", scenes::ASSETS));
            PathInProject::new(&place.ok()?).ok()
        });
        places.collect()
    }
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
