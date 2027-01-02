// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine from its start to its end: joining it, listening to it, and its pictures.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{Context, Task};
use wrensmith_link::app::{Engine as Link, News};
use wrensmith_link::message::{End, Event, Input, ProjectFolder};

use super::Engine;
use super::closed::Closed;
use super::problems::Problem;
use super::process::{Process, Why};
use super::showing::NotTaken;
use crate::tools;

/// How long the engine may take for a question. A large scene waits for the disk.
pub(super) const ANSWERS: Duration = Duration::from_secs(120);

/// How far the engine is.
pub(super) enum Stage {
    /// Nobody needs it yet.
    Rests,
    /// It starts, for the first time or after a crash.
    Starts {
        /// Nothing during the pause before the start. Dropping it ends the process.
        process: Option<Process>,
        is_again: bool,
    },
    Runs(Running),
    /// It cannot start, or it ended too often. Only a person starts it again.
    GaveUp(Option<Why>),
}

/// What the engine got so far.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Has {
    Nothing,
    /// The project is open in it.
    Project,
    /// It gets the scene in front too, and every change of it.
    Scene,
}

pub(super) struct Running {
    pub(super) link: Arc<Link>,
    pub(super) since: Instant,
    /// It does not get to its messages.
    pub(super) is_silent: bool,
    /// The graphics card gets its programs ready, so the picture lacks something.
    pub(super) is_preparing: bool,
    /// The folder that it got, and what waits until it is open. Nothing before the first scene.
    pub(super) opens: Option<(ProjectFolder, Task<()>)>,
    pub(super) has: Has,
    /// Dropping it ends the process.
    _process: Process,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Then it ends in good order. Its process has a time limit in any case.
        self.link.ask(End {}, ANSWERS).let_go();
    }
}

impl Engine {
    pub(super) fn begin(&mut self, pause: Duration, is_again: bool, cx: &mut Context<Self>) {
        let Some(game) = self.game.clone() else {
            return;
        };
        let bevy = game.bevy.clone();
        let looking = game.folder(cx);
        self.stage = Stage::Starts {
            process: None,
            is_again,
        };
        let programs = tools::programs(cx);
        let folders = tools::folders(cx);
        let game = self.game.as_ref().filter(|_| !self.knows_left_closed);
        let left_closed = game.and_then(|game| Closed::find(game.place.clone(), cx));
        self.work = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(pause).await;
            if let Some(left_closed) = left_closed {
                let found = left_closed.await;
                let goes_on = this.update(cx, |this, cx| this.take_known(found, cx));
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
            // The window can close at any moment, and the engine ends with it.
            let (Some(programs), Some(folders)) = (programs.await, folders) else {
                drop(this.update(cx, |this, cx| this.gave_up(Some(Why::NoPrograms), cx)));
                return;
            };
            if let Err(why) = looking.await {
                drop(this.update(cx, |this, cx| {
                    this.stage = Stage::Rests;
                    this.has_no_folder(why, cx);
                }));
                return;
            }
            let begun = this.update(cx, |this, _| {
                let own = Process::start(programs, folders, bevy);
                let joined = own.joined();
                if let Stage::Starts { process, .. } = &mut this.stage {
                    *process = Some(own);
                }
                joined
            });
            let Ok(joined) = begun else {
                return;
            };
            let link = match joined.await {
                Ok(link) => Arc::new(link),
                Err(why) => {
                    drop(this.update(cx, |this, cx| this.did_not_join(why, cx)));
                    return;
                }
            };
            let own = Arc::clone(&link);
            if this.update(cx, |this, cx| this.joined(own, cx)).is_err() {
                return;
            }
            while let Some(news) = link.next_news().await {
                if matches!(news, News::Gone { .. }) {
                    // The link ends each question before it says this, so what the engine still told about
                    // the project comes first.
                    let answer = this.update(cx, |this, _| this.last_answer());
                    if let Ok(Some(answer)) = answer {
                        answer.await;
                    }
                }
                if this.update(cx, |this, cx| this.hear(news, cx)).is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    pub(super) fn joined(&mut self, link: Arc<Link>, cx: &mut Context<Self>) {
        let Stage::Starts { process, .. } = &mut self.stage else {
            return;
        };
        let Some(process) = process.take() else {
            return;
        };
        let has = self.has_focus;
        link.input(Input::Focus { has });
        self.give_tool(&link);
        self.placed.clear();
        self.stage = Stage::Runs(Running {
            link,
            since: cx.background_executor().now(),
            is_silent: false,
            is_preparing: false,
            opens: None,
            has: Has::Nothing,
            _process: process,
        });
        self.give_view(cx);
        self.problems.forget_the_engine();
        // A look that goes on hands over to this engine too.
        if self.looking.is_none() {
            self.load(cx);
        }
        self.look(cx);
        cx.notify();
    }

    /// Takes what still waits for the answer of the engine about the project.
    fn last_answer(&mut self) -> Option<Task<()>> {
        match &mut self.stage {
            Stage::Runs(running) => running.opens.take().map(|(_, opens)| opens),
            _ => None,
        }
    }

    /// Takes the pictures of the engine, as long as somebody sees them.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &self.stage else {
            return;
        };
        if !self.is_seen || self.pictures.is_some() {
            return;
        }
        let link = Arc::clone(&running.link);
        let screen = self.screen.downgrade();
        self.pictures = Some(cx.spawn(async move |this, cx| {
            while let Some(picture) = link.next_picture().await {
                let Ok(is_shown) = screen.update(cx, |screen, _| screen.take(picture)) else {
                    return;
                };
                if !is_shown {
                    continue;
                }
                let told = this.update(cx, |this, cx| {
                    this.ends.works();
                    this.refusals.works();
                    if let Some(scene) = &this.front
                        && let Some(scene) = this.on_trial.take(scene)
                    {
                        this.remember(&scene, false, cx);
                    }
                    this.screen.update(cx, |_, cx| cx.notify());
                });
                if told.is_err() {
                    return;
                }
            }
        }));
    }

    pub(super) fn hear(&mut self, news: News, cx: &mut Context<Self>) {
        let Stage::Runs(running) = &mut self.stage else {
            return;
        };
        match news {
            News::Event(Event::Preparing { goes_on }) => running.is_preparing = goes_on,
            // One can come late, and the folder is back since then. So it is not said here which it is.
            News::Event(Event::FolderMissing { .. }) => return self.lack_the_folder(cx),
            News::Event(Event::ViewChanged { scene, state }) => {
                self.hear_of_the_camera(scene.as_ref(), state.through, cx);
                return self.hear_of_the_view(scene, &state, cx);
            }
            News::Event(Event::CameraMoved {
                scene,
                camera,
                without_transform,
            }) => {
                return self.write_the_place(scene, &camera, without_transform, cx);
            }
            News::Event(Event::SelectionChanged { scene, selection }) => {
                return self.hear_of_the_selection(scene, selection.things, cx);
            }
            News::Event(Event::Unseen { scene, thing, why }) => {
                self.unseen = why.map(|why| (scene, thing, why));
            }
            News::Event(Event::AimsChanged { scene, aims }) => self.aims = Some((scene, aims)),
            News::Event(Event::OtherScenesRead { .. }) => {
                self.other_scenes_read = self.other_scenes_read.saturating_add(1);
                self.scenes.read(cx).other_scenes_changed();
            }
            News::Silent => running.is_silent = true,
            News::Answering => running.is_silent = false,
            News::Event(Event::Problem {
                file,
                scene,
                text,
                reason,
            }) => {
                let problem = Problem { file, text, reason };
                // The engine can still tell about a scene whose tab closed. The card of one that
                // ends the engine says why.
                let is_open = scene.as_ref().is_none_or(|scene| self.tabs.contains(scene));
                if !is_open && !problem.is_fatal() {
                    return;
                }
                if !self.problems.add(scene, problem) {
                    return;
                }
            }
            News::Event(Event::ProblemGone { scene, reason }) => {
                if !self.problems.is_over(scene.as_ref(), reason) {
                    return;
                }
            }
            News::Gone { how, state } => return self.gone(how, &state, cx),
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn stop(&mut self, cx: &mut Context<Self>) {
        self.work = None;
        self.pictures = None;
        self.stage = Stage::Rests;
        // The desk has the engine too, which ends only when nobody has it.
        self.scenes.read(cx).draw_with(None);
        // The next engine gets them anew. What it would refuse again stays refused.
        self.not_taken
            .retain(|_, why| matches!(why, NotTaken::Refused(_)));
        self.clear_the_view(cx);
    }
}
