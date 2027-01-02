// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The scene of the tab in front, on its way from the disk into the view of the engine.

use std::sync::Arc;

use gpui_kit::Context;
use wrensmith_link::app::AskError;
use wrensmith_link::message::{Event, Input, PathInProject, ProjectFolder, Refusal};

use super::Engine;
use super::folder::is_about_the_folder;
use super::problems::Problem;
use super::process::Why;
use super::running::{Has, Stage};
use crate::scenes::open::Heard;

/// Why the engine does not show a scene that is open.
pub(super) enum NotTaken {
    Refused(Refusal),
    TookTooLong,
}

impl Engine {
    /// Opens the scene of the tab in front, also while no engine runs. One that is open already is shown again.
    pub(super) fn load(&mut self, cx: &mut Context<Self>) {
        self.looking = None;
        if !self.is_wanted() {
            return;
        }
        let (Some(game), Some(scene)) = (&self.game, self.front.clone()) else {
            return;
        };
        let looking = game.folder(cx);
        // The engine says them again.
        self.problems.forget(&scene);
        self.not_taken.remove(&scene);
        self.looking = Some(cx.spawn(async move |this, cx| {
            let found = looking.await;
            // Fails when the window closed in the meantime.
            drop(this.update(cx, |this, cx| {
                this.looking = None;
                cx.notify();
                match (found, &this.stage) {
                    (Ok(folder), _) => this.hand_over(folder, &scene, cx),
                    (Err(why), Stage::Runs(_)) => this.has_no_folder(why, cx),
                    // The start of the engine looks too, and says why it does not go on.
                    (Err(Why::Trust(_) | Why::SilentDisk), _) => this.lack_the_folder(cx),
                    _ => {}
                }
            }));
        }));
    }

    /// Opens a scene right after a look at the folder, and the project in the engine when it runs.
    fn hand_over(&mut self, folder: ProjectFolder, scene: &PathInProject, cx: &mut Context<Self>) {
        if self.has_to_find_apart(scene)
            && let Stage::Runs(running) = &mut self.stage
            && running.has == Has::Scene
        {
            // `draw` goes on when that is known.
            self.scenes.read(cx).draw_with(None);
            running.has = Has::Project;
        }
        let own = folder.clone();
        self.scenes
            .update(cx, |scenes, cx| scenes.load(own, scene, cx));
        self.open_the_project(folder, cx);
        if let Stage::Runs(running) = &self.stage {
            // What went down over the scene before never goes up over this one.
            running.link.input(Input::AllReleased {});
        }
    }

    pub(super) fn hear_of_scenes(&mut self, heard: &Heard, cx: &mut Context<Self>) {
        match heard {
            Heard::InFront(scene) => {
                self.find_apart(scene, cx);
                if self.is_in_front(scene) {
                    self.draw(cx);
                }
            }
            Heard::InView(scene) => self.is_shown(scene, cx),
            Heard::NotInView { scene, error } => self.is_not_shown(scene, error, cx),
            Heard::LacksTheFolder => self.lack_the_folder(cx),
            Heard::Problem(Event::Problem {
                file,
                scene,
                text,
                reason,
            }) => {
                let problem = Problem {
                    file: file.clone(),
                    text: text.clone(),
                    reason: reason.clone(),
                };
                if self.of_scenes.add(scene.clone(), problem) {
                    cx.notify();
                }
            }
            Heard::Problem(Event::ProblemGone { scene, reason }) => {
                if self.of_scenes.is_over(scene.as_ref(), *reason) {
                    cx.notify();
                }
            }
            Heard::Problem(_) => {}
        }
    }

    fn is_in_front(&self, scene: &PathInProject) -> bool {
        self.front.as_ref() == Some(scene) && self.is_wanted()
    }

    /// Gives the scene in front to the engine, when both are ready. One that ended an engine never goes to the
    /// next one by itself.
    pub(super) fn draw(&mut self, cx: &mut Context<Self>) {
        let Some(front) = self.front.clone().filter(|front| self.is_in_front(front)) else {
            return;
        };
        let is_ready = matches!(&self.stage, Stage::Runs(running) if running.has == Has::Project);
        if !is_ready || !self.scenes.read(cx).is_in_front(&front) || !self.find_apart(&front, cx) {
            return;
        }
        if let Stage::Runs(running) = &self.stage {
            self.give_all_apart(&running.link);
        }
        let scenes = self.scenes.read(cx);
        if let Stage::Runs(running) = &mut self.stage {
            scenes.draw_with(Some(Arc::clone(&running.link)));
            running.has = Has::Scene;
        }
    }

    fn is_shown(&mut self, scene: &PathInProject, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &self.stage else {
            return;
        };
        if !self.is_in_front(scene) {
            return;
        }
        self.misses.count = 0;
        // Every picture after this input shows the scene.
        let from = self
            .view
            .map(|size| running.link.input(Input::View { size }));
        self.screen
            .update(cx, |screen, _| screen.show(scene.clone(), from));
        self.not_taken.remove(scene);
        self.in_view = Some(scene.clone());
        self.look_as_before(scene, cx);
        self.give_selection(cx);
        cx.notify();
    }

    fn is_not_shown(&mut self, scene: &PathInProject, error: &AskError, cx: &mut Context<Self>) {
        let why = match error {
            // Another answer says so too, and why.
            AskError::Gone | AskError::Refused(Refusal::NoProject) => return,
            AskError::Refused(why) if is_about_the_folder(why) => {
                return self.lack_the_folder(cx);
            }
            AskError::Refused(why) => NotTaken::Refused(why.clone()),
            AskError::TimedOut => NotTaken::TookTooLong,
            _ => NotTaken::Refused(Refusal::NotAnswered),
        };
        self.not_taken.insert(scene.clone(), why);
        cx.notify();
    }

    /// Takes no picture until a scene is in the view.
    pub(super) fn clear_the_view(&mut self, cx: &mut Context<Self>) {
        self.in_view = None;
        self.screen.update(cx, |screen, _| screen.clear());
    }
}
