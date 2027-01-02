// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The next click in the view answers a field, and selects nothing.

use std::time::Duration;

use gpui_kit::{Context, SharedString};
use wrensmith_link::app::Pending;
use wrensmith_link::message::{EndPick, PathInProject, PickThing, Picked};

use super::Engine;
use super::running::{ANSWERS, Stage};

/// A person can look around for the thing as long as they like.
const LONG: Duration = Duration::from_hours(1);

/// What a field waits for.
pub(super) struct Pointing {
    scene: PathInProject,
    /// The name of the field.
    field: SharedString,
}

impl Engine {
    /// Whether a person sees this scene in the view, so that they can click in it.
    pub(crate) fn can_point(&self, scene: &PathInProject) -> bool {
        self.has_in_view(scene) && self.scene_in_view() == Some(scene)
    }

    /// Waits for a click on a thing, for this field. Returns nothing while the view does not have the scene.
    pub(crate) fn begin_to_point(
        &mut self,
        scene: &PathInProject,
        field: SharedString,
        cx: &mut Context<Self>,
    ) -> Option<Pending<Picked>> {
        let Stage::Runs(running) = &self.stage else {
            return None;
        };
        if !self.can_point(scene) {
            return None;
        }
        let scene = scene.clone();
        let question = PickThing {
            scene: scene.clone(),
        };
        let answer = running.link.ask(question, LONG);
        self.pointing = Some(Pointing { scene, field });
        cx.notify();
        Some(answer)
    }

    /// The next click selects again, whether there was an answer or not.
    pub(crate) fn end_pointing(&mut self, cx: &mut Context<Self>) {
        if self.pointing.take().is_none() {
            return;
        }
        if let Stage::Runs(running) = &self.stage {
            let end = running.link.ask(EndPick {}, ANSWERS);
            // An engine that does not answer has no question any more.
            cx.spawn(async move |_, _| drop(end.await)).detach();
        }
        cx.notify();
    }

    /// Returns the name of the field that waits for a click in this scene.
    pub(crate) fn points_for(&self, scene: &PathInProject) -> Option<&SharedString> {
        let pointing = self.pointing.as_ref();
        let pointing = pointing.filter(|pointing| pointing.scene == *scene);
        pointing.map(|pointing| &pointing.field)
    }
}
