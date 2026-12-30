// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use crate::message::{AnyQuestion, PathInProject, ProjectFolder, ViewSize};

/// What is open in the engine, as far as the app knows.
///
/// The app keeps it by itself while it asks things, so it is still there after a crash. The
/// changes in a scene are not in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LastState {
    project: Option<ProjectFolder>,
    scenes: Vec<Scene>,
    view: Option<ViewSize>,
    /// The questions that will change this when they work.
    asked: Vec<(u64, AnyQuestion)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Scene {
    path: PathInProject,
    /// The questions that ask to load it. It was open before when `open` is set.
    loading: Vec<u64>,
    open: bool,
}

impl LastState {
    /// Returns the project that is open.
    #[must_use]
    pub const fn project(&self) -> Option<&ProjectFolder> {
        self.project.as_ref()
    }

    /// Returns the scenes that are open or being loaded. The last one is in the view.
    pub fn scenes(&self) -> impl Iterator<Item = &PathInProject> {
        self.scenes.iter().map(|scene| &scene.path)
    }

    /// Returns the scenes that the engine was asked to load, and that it did not finish. When
    /// it crashed, one of them may be the reason.
    pub fn loading(&self) -> impl Iterator<Item = &PathInProject> {
        self.scenes
            .iter()
            .filter(|scene| !scene.loading.is_empty())
            .map(|scene| &scene.path)
    }

    /// Returns the size of the view.
    #[must_use]
    pub const fn view(&self) -> Option<ViewSize> {
        self.view
    }

    pub(super) fn set_view(&mut self, view: ViewSize) {
        self.view = Some(view);
    }

    /// Notes a question that goes to the engine.
    pub(super) fn asks(&mut self, number: u64, question: &AnyQuestion) {
        match question {
            AnyQuestion::LoadScene(question) => {
                let at = self.position(&question.scene);
                let mut scene = at.map_or_else(
                    || Scene {
                        path: question.scene.clone(),
                        loading: Vec::new(),
                        open: false,
                    },
                    |at| self.scenes.remove(at),
                );
                scene.loading.push(number);
                self.scenes.push(scene);
            }
            // The project counts from the start, so a crash while it opens is tried again.
            AnyQuestion::OpenProject(question) => {
                self.project = Some(question.folder.clone());
                self.scenes.clear();
            }
            AnyQuestion::CloseProject(_) | AnyQuestion::CloseScene(_) | AnyQuestion::End(_) => {}
        }
        self.asked.push((number, question.clone()));
    }

    /// Notes how the engine answered.
    pub(super) fn answered(&mut self, number: u64, worked: bool) {
        let Some(at) = self.asked.iter().position(|(other, _)| *other == number) else {
            return;
        };
        match self.asked.remove(at).1 {
            AnyQuestion::LoadScene(_) => {
                let scene = self
                    .scenes
                    .iter_mut()
                    .find(|scene| scene.loading.contains(&number));
                if let Some(scene) = scene {
                    scene.loading.retain(|other| *other != number);
                    scene.open |= worked;
                }
                self.scenes
                    .retain(|scene| scene.open || !scene.loading.is_empty());
            }
            AnyQuestion::CloseScene(question) if worked => {
                // One that is asked for again since then stays.
                if let Some(at) = self.position(&question.scene) {
                    if let Some(scene) = self.scenes.get_mut(at) {
                        scene.open = false;
                    }
                    self.scenes
                        .retain(|scene| !scene.loading.is_empty() || scene.open);
                }
            }
            AnyQuestion::CloseProject(_) if worked && !self.opens_later(number) => {
                self.project = None;
                self.scenes.clear();
            }
            AnyQuestion::OpenProject(_) if !worked && !self.opens_later(number) => {
                self.project = None;
                self.scenes.clear();
            }
            _ => {}
        }
    }

    /// Whether a project is being opened that was asked for after this question.
    fn opens_later(&self, number: u64) -> bool {
        self.asked.iter().any(|(other, question)| {
            *other > number && matches!(question, AnyQuestion::OpenProject(_))
        })
    }

    fn position(&self, path: &PathInProject) -> Option<usize> {
        self.scenes.iter().position(|scene| scene.path == *path)
    }
}
