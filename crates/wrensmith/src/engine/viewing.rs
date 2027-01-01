// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tool in the view, and what is selected. The engine has the last word, and a new one gets both again.

use gpui_kit::Context;
use wrensmith_link::app::{AskError, Engine as Link};
use wrensmith_link::message::{
    ChangeView, HandleTool, PathInProject, Select, SelectHow, SelectWhat, ThingNumber, ViewChange,
    ViewState,
};

use super::Engine;
use super::running::{ANSWERS, Stage};

/// What the engine said last about its view.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Viewing {
    tool: HandleTool,
    /// A flat scene has no handles.
    is_flat: bool,
}

impl Engine {
    /// Returns the tool for a scene, or nothing while it is not in the view or has no handles.
    pub(crate) fn tool(&self, scene: &PathInProject) -> Option<HandleTool> {
        let has_handles = self.in_view.as_ref() == Some(scene) && !self.viewing.is_flat;
        has_handles.then_some(self.viewing.tool)
    }

    /// Takes another tool. The engine says when it has it.
    pub(crate) fn take_tool(&self, tool: HandleTool) {
        if let Stage::Runs(running) = &self.stage {
            ask_for(tool, &running.link);
        }
    }

    /// Gives a new engine the tool of the one before.
    pub(super) fn give_tool(&self, link: &Link) {
        if self.viewing.tool != HandleTool::default() {
            ask_for(self.viewing.tool, link);
        }
    }

    /// Notes how the view stands. While the camera moves this comes with every picture, and mostly nothing of it
    /// is new here.
    pub(super) fn hear_of_the_view(&mut self, state: &ViewState, cx: &mut Context<Self>) {
        let now = Viewing {
            tool: state.tool,
            is_flat: state.is_flat,
        };
        if self.viewing != now {
            self.viewing = now;
            cx.notify();
        }
    }

    /// Returns what is selected in a scene. The last one was selected last.
    pub(crate) fn selected(&self, scene: &PathInProject) -> &[ThingNumber] {
        self.selected.get(scene).map_or(&[], Vec::as_slice)
    }

    /// Selects these things and nothing else, also while the 3D view does not run.
    #[expect(dead_code, reason = "the list of things in a scene needs it (#94)")]
    pub(crate) fn select(
        &mut self,
        scene: &PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        self.hear_of_the_selection(scene.clone(), things, cx);
        if self.in_view.as_ref() == Some(scene) {
            self.give_selection(cx);
        }
    }

    /// Gives the engine what is selected in the scene in its view.
    pub(super) fn give_selection(&self, cx: &Context<Self>) {
        let (Stage::Runs(running), Some(scene)) = (&self.stage, &self.in_view) else {
            return;
        };
        if let Some(things) = self.selected.get(scene) {
            let question = Select {
                scene: scene.clone(),
                what: SelectWhat::Things(things.clone()),
                how: SelectHow::Only,
            };
            let (answer, scene, things) = (
                running.link.ask(question, ANSWERS),
                scene.clone(),
                things.clone(),
            );
            cx.spawn(async move |this, cx| {
                // One of them went while no engine ran.
                if let Err(AskError::Refused(_)) = answer.await {
                    drop(this.update(cx, |this, cx| {
                        if this.selected(&scene) == things {
                            this.hear_of_the_selection(scene, Vec::new(), cx);
                        }
                    }));
                }
            })
            .detach();
        }
    }

    pub(super) fn hear_of_the_selection(
        &mut self,
        scene: PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        // The engine can still tell about a scene whose tab closed.
        if self.tabs.contains(&scene) && self.selected(&scene) != things {
            self.selected.insert(scene, things);
            cx.notify();
        }
    }
}

fn ask_for(tool: HandleTool, link: &Link) {
    let changes = vec![ViewChange::Tool(tool)];
    link.ask(ChangeView { changes }, ANSWERS).let_go();
}
