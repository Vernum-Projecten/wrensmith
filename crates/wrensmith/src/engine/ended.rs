// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the app does when the engine ended without being asked, or did not start.

use std::time::Duration;

use gpui_kit::Context;
use wrensmith_link::app::{Gone, LastState};
use wrensmith_link::message::Leaving;

use super::blame::{LONG_WORK, With};
use super::problems::Problem;
use super::process::Why;
use super::running::Stage;
use super::tries::Tries;
use super::{Engine, Scene};

impl Engine {
    /// Goes on after the engine ended without being asked.
    pub(super) fn gone(&mut self, how: Gone, state: &LastState, cx: &mut Context<Self>) {
        tracing::warn!(?how, "the engine is gone");
        let mut worked = Duration::ZERO;
        if let Stage::Runs(running) = &self.stage {
            let now = cx.background_executor().now();
            worked = now.saturating_duration_since(running.since);
            // One without a scene did little, such as telling a mistake in it, so it proves less.
            if state.reached().is_none() && worked < LONG_WORK {
                worked = Duration::ZERO;
            }
            self.tries.worked_for(worked);
        }
        if how == Gone::Left(Leaving::NoGraphics) {
            self.gave_up(Some(Why::NoGraphics), cx);
            return;
        }
        if let Some(fault) = self.problems.of_the_card().cloned() {
            self.met_a_fault_of_the_card(fault, state, worked, cx);
        } else {
            self.find_the_guilty(state, worked, cx);
            self.stop(cx);
            if self.is_wanted() {
                self.begin_after_a_pause(None, cx);
            }
        }
        cx.notify();
    }

    /// Starts the engine again after a fault that can go away by itself, and blames no scene for it.
    ///
    /// When no try helps, a shader can still be one that only this scene needs. Then it stays closed,
    /// and the others open. That is not remembered, because a new driver can change it.
    fn met_a_fault_of_the_card(
        &mut self,
        fault: Problem,
        state: &LastState,
        worked: Duration,
        cx: &mut Context<Self>,
    ) {
        self.stop(cx);
        if !self.is_wanted() {
            return;
        }
        let scene = state.reached();
        let scene = scene.filter(|_| fault.is_a_refused_shader());
        // A late one gives the engine all its tries again, so it has a count of its own.
        let is_late = Tries::is_steady(worked);
        let is_too_often =
            is_late && scene.is_some_and(|scene| self.refusals.add_late(scene, worked));
        if !is_too_often && let Some(pause) = self.tries.next() {
            return self.begin(pause, true, cx);
        }
        match scene.filter(|scene| self.refusals.closes(scene)) {
            Some(scene) => {
                self.scenes
                    .insert(scene.clone(), Scene::LeftClosed(Some(fault)));
                self.tries = Tries::default();
            }
            None => self.gave_up(Some(Why::Card(fault)), cx),
        }
    }

    /// Leaves a scene closed when the engine ends because of it.
    fn find_the_guilty(&mut self, state: &LastState, worked: Duration, cx: &mut Context<Self>) {
        let mut suspects = state.suspects();
        let with = match (state.blamed(), suspects.next(), suspects.next()) {
            (Some(scene), ..) => With::Named(scene),
            (None, Some(scene), None) => With::Opening(scene),
            // The next start opens only one of them, and then it is clear.
            (None, Some(_), Some(_)) => return,
            // The one in front can be one that did not open.
            (None, None, _) => match state.reached() {
                Some(scene) => With::Drawing(scene),
                None => return,
            },
        };
        if self.ends.add(with, worked) {
            let (With::Named(scene) | With::Opening(scene) | With::Drawing(scene)) = with;
            let why = self.problems.why_it_ended(scene).cloned();
            // Without a reason only the scene is left as one.
            if why.as_ref().is_none_or(Problem::can_be_the_scene) {
                self.remember(scene, true, cx);
            }
            self.scenes.insert(scene.clone(), Scene::LeftClosed(why));
            // The others get all their tries.
            self.tries = Tries::default();
        }
    }

    pub(super) fn did_not_join(&mut self, why: Why, cx: &mut Context<Self>) {
        tracing::warn!(?why, "the engine did not come");
        if why.can_pass() {
            self.begin_after_a_pause(Some(why), cx);
        } else {
            self.gave_up(Some(why), cx);
        }
    }

    pub(super) fn begin_after_a_pause(&mut self, why: Option<Why>, cx: &mut Context<Self>) {
        match self.tries.next() {
            Some(pause) => self.begin(pause, true, cx),
            None => self.gave_up(why, cx),
        }
    }

    pub(super) fn gave_up(&mut self, why: Option<Why>, cx: &mut Context<Self>) {
        self.stop(cx);
        self.stage = Stage::GaveUp(why);
        cx.notify();
    }
}
