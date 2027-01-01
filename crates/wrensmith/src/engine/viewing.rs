// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tool in the view, and what is selected. The engine has the last word, and a new one gets both again.

use gpui_kit::Context;
use wrensmith_link::app::{AskError, Engine as Link, Pending};
use wrensmith_link::message::{
    CameraMove, ChangeView, HandleSpace, HandleTool, MoveCamera, PathInProject, Select, SelectHow,
    SelectWhat, SnapSteps, ThingNumber, ViewChange, ViewState,
};

use super::Engine;
use super::running::{ANSWERS, Stage};

/// What the engine said last about its view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Viewing {
    tool: HandleTool,
    space: HandleSpace,
    snapping: Snapping,
    steps: SnapSteps,
    /// A flat scene has no handles.
    is_flat: bool,
    /// The engine hears the keys now: a button of the mouse is down, or a key that it has is not up yet.
    is_busy: bool,
    gesture: Option<u64>,
}

/// Whether the handles go in steps.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Snapping {
    /// The person switched it on.
    is_on: bool,
    /// The key is down that does the opposite.
    is_other_way: bool,
}

impl Snapping {
    const fn goes_in_steps(self) -> bool {
        self.is_on != self.is_other_way
    }
}

/// How the handles work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Tools {
    /// Nothing while no scene with handles is in the view.
    pub(crate) tool: Option<HandleTool>,
    pub(crate) space: HandleSpace,
    /// Whether they go in steps.
    pub(crate) snaps: bool,
    pub(crate) steps: SnapSteps,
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

    /// Notes that a key went down in the view. Nobody hears the end of a choice from a menu, so that begins none.
    pub(crate) fn begin_gesture(&mut self, cx: &mut Context<Self>) {
        let gesture = self.gesture(cx);
        self.viewing.gesture = Some(gesture);
    }

    /// Returns the gesture of the key that is down, or a new one. All steps of it are one step of undo.
    pub(crate) fn gesture(&self, cx: &mut Context<Self>) -> u64 {
        let scenes = &self.scenes;
        let new = || scenes.update(cx, |scenes, _| scenes.new_gesture());
        self.viewing.gesture.unwrap_or_else(new)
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

    /// Changes how the view stands. It counts at once, because the next key can come before the engine answers.
    pub(crate) fn change_view(&mut self, change: ViewChange, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &self.stage else {
            return;
        };
        match &change {
            ViewChange::Tool(tool) => self.viewing.tool = *tool,
            ViewChange::Space(space) => self.viewing.space = *space,
            ViewChange::Steps(steps) => self.viewing.steps = *steps,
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

    /// Returns how the handles of the scene in the view work.
    pub(crate) fn tools(&self) -> Tools {
        let Viewing {
            space,
            snapping,
            steps,
            ..
        } = self.viewing;
        Tools {
            tool: self.scene_in_view().and_then(|scene| self.tool(scene)),
            space,
            snaps: snapping.is_on,
            steps,
        }
    }

    /// Lets the handles go in steps from now on, or not.
    pub(crate) fn switch_snapping(&mut self, is_on: bool, cx: &mut Context<Self>) {
        let is_other_way = self.viewing.snapping.is_other_way;
        self.snap(
            Snapping {
                is_on,
                is_other_way,
            },
            cx,
        );
        cx.notify();
    }

    /// Does the opposite of the switch as long as a key is down, also in the middle of a drag.
    pub(crate) fn snap_the_other_way(&mut self, is_other_way: bool, cx: &mut Context<Self>) {
        let is_on = self.viewing.snapping.is_on;
        self.snap(
            Snapping {
                is_on,
                is_other_way,
            },
            cx,
        );
    }

    fn snap(&mut self, now: Snapping, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.viewing.snapping, now);
        if before.goes_in_steps() != now.goes_in_steps() {
            self.change_view(ViewChange::Snaps(now.goes_in_steps()), cx);
        }
    }

    /// Gives a new engine the tool of the one before, with its axes and steps.
    pub(super) fn give_tool(&self, link: &Link) {
        let Viewing {
            tool,
            space,
            snapping,
            steps,
            ..
        } = self.viewing;
        let changes = vec![
            ViewChange::Tool(tool),
            ViewChange::Space(space),
            ViewChange::Steps(steps),
            ViewChange::Snaps(snapping.goes_in_steps()),
        ];
        ask_for(changes, link).let_go();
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
            (now.tool, now.space, now.steps) = (state.tool, state.space, state.steps);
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
    pub(crate) fn select(
        &mut self,
        scene: &PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        self.note_the_selection(scene.clone(), things, cx);
        if self.in_view.as_ref() == Some(scene) {
            self.give_selection(cx);
        }
    }

    /// Gives the engine what is selected in the scene in its view.
    pub(super) fn give_selection(&mut self, cx: &Context<Self>) {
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
            self.own_selects.push(scene.clone());
            cx.spawn(async move |this, cx| {
                let answer = answer.await;
                // Fails when the window closed in the meantime.
                drop(this.update(cx, |this, cx| {
                    let own = this.own_selects.iter().position(|own| *own == scene);
                    if let Some(own) = own {
                        this.own_selects.swap_remove(own);
                    }
                    // One of them went while no engine ran.
                    if matches!(answer, Err(AskError::Refused(_)))
                        && this.selected(&scene) == things
                    {
                        this.note_the_selection(scene, Vec::new(), cx);
                    }
                }));
            })
            .detach();
        }
    }

    /// Takes over what the engine says. While it has not answered a choice from here, its news is older than that.
    pub(super) fn hear_of_the_selection(
        &mut self,
        scene: PathInProject,
        things: Vec<ThingNumber>,
        cx: &mut Context<Self>,
    ) {
        if !self.own_selects.contains(&scene) {
            self.note_the_selection(scene, things, cx);
        }
    }

    fn note_the_selection(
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
