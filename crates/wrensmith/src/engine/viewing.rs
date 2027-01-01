// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the mouse does in the view. The engine has the last word, and a new one gets the same tool.

use gpui_kit::Context;
use wrensmith_link::app::Engine as Link;
use wrensmith_link::message::{ChangeView, HandleTool, PathInProject, ViewChange, ViewState};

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
}

fn ask_for(tool: HandleTool, link: &Link) {
    let changes = vec![ViewChange::Tool(tool)];
    link.ask(ChangeView { changes }, ANSWERS).let_go();
}
