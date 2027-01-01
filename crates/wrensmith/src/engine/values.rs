// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the inspector asks the engine.

use wrensmith_link::app::Pending;
use wrensmith_link::message::{PathInProject, Question};

use super::Engine;
use super::running::{ANSWERS, Stage};

impl Engine {
    /// Asks the engine about the scene in its view. Returns nothing while it does not have that scene there.
    pub(crate) fn ask_about<Q: Question>(
        &self,
        scene: &PathInProject,
        question: Q,
    ) -> Option<Pending<Q::Answer>> {
        match &self.stage {
            Stage::Runs(running) if self.in_view.as_ref() == Some(scene) => {
                Some(running.link.ask(question, ANSWERS))
            }
            _ => None,
        }
    }

    /// Whether the engine has a scene in its view and can say what its things are.
    pub(crate) fn has_in_view(&self, scene: &PathInProject) -> bool {
        matches!(self.stage, Stage::Runs(_)) && self.in_view.as_ref() == Some(scene)
    }
}
