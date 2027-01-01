// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The engine from its start to its end: joining it, listening to it, and its pictures.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{Context, Task};
use wrensmith_link::app::{Engine as Link, News};
use wrensmith_link::message::{End, Event, Input, ProjectFolder};

use super::closed::Closed;
use super::problems::Problem;
use super::process::{Process, Why};
use super::{Engine, Scene};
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

pub(super) struct Running {
    pub(super) link: Arc<Link>,
    pub(super) since: Instant,
    /// It does not get to its messages.
    pub(super) is_silent: bool,
    /// The graphics card gets its programs ready, so the picture lacks something.
    pub(super) is_preparing: bool,
    /// The folder that it got, and what waits until it is open. Nothing before the first scene.
    pub(super) opens: Option<(ProjectFolder, Task<()>)>,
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
                let goes_on = this.update(cx, |this, cx| this.take_left_closed(found, cx));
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
                    // the project and the scene comes first, such as a mistake in it.
                    let answers = this.update(cx, |this, _| this.last_answers());
                    for answer in answers.into_iter().flatten().flatten() {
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
        if let Some(size) = self.view {
            link.input(Input::View { size });
        }
        let has = self.has_focus;
        link.input(Input::Focus { has });
        self.stage = Stage::Runs(Running {
            link,
            since: cx.background_executor().now(),
            is_silent: false,
            is_preparing: false,
            opens: None,
            _process: process,
        });
        self.problems.forget_the_engine();
        self.load(cx);
        self.look(cx);
        cx.notify();
    }

    /// Takes what still waits for an answer of the engine about the project, and then about the scene.
    pub(super) fn last_answers(&mut self) -> [Option<Task<()>>; 2] {
        let opens = match &mut self.stage {
            Stage::Runs(running) => running.opens.take().map(|(_, opens)| opens),
            _ => None,
        };
        // A look at the folder says nothing about this engine, and the next one needs a look of its own.
        let loading = self.loading.take().filter(|loading| loading.is_asked);
        [opens, loading.map(|loading| loading.task)]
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
        self.loading = None;
        self.pictures = None;
        self.stage = Stage::Rests;
        // The next engine opens them anew. What was wrong with a file stays wrong.
        self.scenes
            .retain(|_, scene| matches!(scene, Scene::Refused(_) | Scene::LeftClosed(_)));
        self.screen.update(cx, |screen, _| screen.clear());
    }
}
