// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tool in the view, and what is selected. The engine has the last word, and a new one gets both again.

use gpui_kit::Context;
use wrensmith_link::app::{AskError, Engine as Link, Pending};
use wrensmith_link::message::{
    CameraMove, ChangeView, HandleSpace, HandleTool, MoveCamera, PathInProject, Select, SelectHow,
    SelectWhat, ThingNumber, ViewChange, ViewState,
};

use super::Engine;
use super::running::{ANSWERS, Stage};

/// What the engine said last about its view.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Viewing {
    tool: HandleTool,
    space: HandleSpace,
    /// What the app asked for last, so that it asks only for something new.
    snaps: bool,
    /// A flat scene has no handles.
    is_flat: bool,
    /// The engine hears the keys now: a button of the mouse is down, or a key that it has is not up yet.
    is_busy: bool,
    gesture: Option<u64>,
}

impl Engine {
    /// Returns the tool for a scene, or nothing while it is not in the view or has no handles.
    pub(crate) fn tool(&self, scene: &PathInProject) -> Option<HandleTool> {
        let has_handles = self.in_view.as_ref() == Some(scene) && !self.viewing.is_flat;
        has_handles.then_some(self.viewing.tool)
    }

    /// Notes whether the engine hears the keys now, such as for a flight.
    pub(crate) const fn set_busy(&mut self, is_busy: bool) {
        self.viewing.is_busy = is_busy;
    }

    /// Whether a key belongs to the engine before it is for a command.
    pub(crate) const fn is_busy(&self) -> bool {
        self.viewing.is_busy
    }

    /// Returns the gesture of the key that is down. All steps of it are one step of undo.
    pub(crate) fn gesture(&mut self, cx: &mut Context<Self>) -> u64 {
        let scenes = &self.scenes;
        let new = || scenes.update(cx, |scenes, _| scenes.new_gesture());
        *self.viewing.gesture.get_or_insert_with(new)
    }

    /// Lets the next step be one of its own, because a key went up or the focus went elsewhere.
    pub(crate) const fn end_gesture(&mut self) {
        self.viewing.gesture = None;
    }

    /// Whether the engine shows the scene that a person works in.
    pub(crate) fn is_in_view(&self) -> bool {
        self.in_view.is_some() && self.in_view.as_ref() == self.scene_in_view()
    }

    /// Brings the camera to what is selected, or to the whole scene when nothing is.
    pub(crate) fn look_at_selection(&self) {
        if let Stage::Runs(running) = &self.stage {
            let to = CameraMove::Selection;
            running.link.ask(MoveCamera { to }, ANSWERS).let_go();
        }
    }

    /// Returns whose axes the handles follow.
    pub(crate) const fn space(&self) -> HandleSpace {
        self.viewing.space
    }

    /// Changes how the view stands. It counts at once, because the next key can come before the engine answers.
    pub(crate) fn change_view(&mut self, change: ViewChange, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &self.stage else {
            return;
        };
        match &change {
            ViewChange::Tool(tool) => self.viewing.tool = *tool,
            ViewChange::Space(space) => self.viewing.space = *space,
            _ => {}
        }
        let answer = ask_for(vec![change], &running.link);
        self.changes_asked = self.changes_asked.saturating_add(1);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            drop(this.update(cx, |this, cx| {
                this.changes_asked = this.changes_asked.saturating_sub(1);
                if let Ok(state) = answer {
                    this.hear_of_the_view(&state, cx);
                }
            }));
        })
        .detach();
    }

    /// Lets the handles move in steps, or not, also in the middle of a drag.
    pub(crate) fn set_snaps(&mut self, snaps: bool, cx: &mut Context<Self>) {
        if self.viewing.snaps != snaps {
            self.viewing.snaps = snaps;
            self.change_view(ViewChange::Snaps(snaps), cx);
        }
    }

    /// Gives a new engine the tool and the axes of the one before.
    pub(super) fn give_tool(&mut self, link: &Link) {
        self.viewing.snaps = false;
        let Viewing { tool, space, .. } = self.viewing;
        if (tool, space) != Default::default() {
            ask_for(vec![ViewChange::Tool(tool), ViewChange::Space(space)], link).let_go();
        }
    }

    /// Notes how the view stands. While the camera moves this comes with every picture, and mostly nothing of it
    /// is new here.
    pub(super) fn hear_of_the_view(&mut self, state: &ViewState, cx: &mut Context<Self>) {
        let mut now = Viewing {
            is_flat: state.is_flat,
            ..self.viewing
        };
        // What it said before it heard of the newest change is old.
        if self.changes_asked == 0 {
            (now.tool, now.space) = (state.tool, state.space);
        }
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

fn ask_for(changes: Vec<ViewChange>, link: &Link) -> Pending<ViewState> {
    link.ask(ChangeView { changes }, ANSWERS)
}
