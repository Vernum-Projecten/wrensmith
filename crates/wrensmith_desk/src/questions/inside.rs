// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Keeps a scene from coming into itself, also through others. Bevy shows nothing of such a scene.

use std::collections::{BTreeMap, BTreeSet};

use wrensmith_link::Trouble;
use wrensmith_link::message::{PathInProject, ReasonCode, Refusal, Text};
use wrensmith_project::{ProjectRoot, scenes};
use wrensmith_scene::{Document, file};

use crate::open::Scenes;
use crate::project::SceneUses;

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

    /// Returns the scenes that start from this one. It reads every scene of the project.
    pub(super) fn of(&self, scene: &PathInProject) -> SceneUses {
        let found = scenes::find(&self.project);
        let mut all: BTreeSet<_> = self.open.keys().cloned().collect();
        let mut is_incomplete = found.incomplete || found.stopped.is_some();
        for path in &found.scenes {
            let place = self.project.resolve(path).ok();
            match place.and_then(|place| PathInProject::new(&place).ok()) {
                Some(path) => drop(all.insert(path)),
                None => is_incomplete = true,
            }
        }
        let mut scenes = Vec::new();
        for other in all.into_iter().filter(|other| other != scene) {
            match self.names(&other) {
                Some(names) if self.find(&names).contains(scene) => scenes.push(other),
                Some(_) => {}
                None => is_incomplete = true,
            }
        }
        SceneUses {
            scenes,
            is_incomplete,
        }
    }

    pub(super) fn is_open(&self, scene: &PathInProject) -> bool {
        self.open.contains_key(scene)
    }

    /// Returns the scenes that start from this one, and all ways in which it is written.
    pub(super) fn names_of(&self, scene: &PathInProject) -> (Vec<PathInProject>, BTreeSet<String>) {
        let mut written = BTreeSet::new();
        let users = self.of(scene).scenes;
        for user in &users {
            let names = self.names(user).into_iter().flatten();
            written.extend(names.filter(|name| self.find_one(name).as_ref() == Some(scene)));
        }
        (users, written)
    }

    /// A file that is missing or is no scene has nothing in it, and Bevy shows nothing of it.
    fn inside(&self, scene: &PathInProject) -> Vec<PathInProject> {
        self.find(&self.names(scene).unwrap_or_default())
    }

    /// Returns what a scene starts from, as it is written there. Nobody knows that of a file that cannot be read.
    fn names(&self, scene: &PathInProject) -> Option<BTreeSet<String>> {
        if let Some(inside) = self.open.get(scene) {
            return Some(inside.clone());
        }
        let text = scene.resolve(&self.project).ok();
        let text = text.and_then(|place| file::read(&place).ok());
        let document = text.and_then(|text| Document::read(&text).ok());
        document.map(|document| document.other_scenes())
    }

    fn find(&self, files: &BTreeSet<String>) -> Vec<PathInProject> {
        files
            .iter()
            .filter_map(|file| self.find_one(file))
            .collect()
    }

    fn find_one(&self, file: &str) -> Option<PathInProject> {
        let place = self.project.resolve(format!("{}/{file}", scenes::ASSETS));
        PathInProject::new(&place.ok()?).ok()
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
