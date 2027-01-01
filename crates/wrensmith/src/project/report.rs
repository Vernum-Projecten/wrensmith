// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the list of background work says about the build of a project (DSK-10).

use std::mem;
use std::rc::Rc;

use gpui_kit::{Action, AnyWindowHandle, App, Context, Entity, SharedString};
use wrensmith_build::Failure;
use wrensmith_link::message::PathInProject;

use super::build::AtWork;
use super::{Project, Stage, card, problems, words};
use crate::computer::Computer;
use crate::language::Text;
use crate::messages::{self, Act, Words};
use crate::panels::documents::{Close, Open};
use crate::work::{Begin, End, Now, Running, Way};
use crate::{opening, projects};

impl Project {
    /// Puts a build in the list, from the moment that somebody asked for it.
    pub(super) fn report_a_build(&mut self, cx: &mut Context<Self>) {
        if self.report.is_none() {
            let begin = self.begins(cx);
            self.report = Some(Running::begin(begin, self.now(cx), cx));
        }
    }

    /// Brings the list up to date. Call it when anything of the project changed.
    pub(super) fn report(&mut self, cx: &mut Context<Self>) {
        let waits = self.report.is_some() && matches!(self.stage, Stage::Checking);
        if waits != self.covers_the_check.is_some() {
            let computer = self.computer.clone();
            self.covers_the_check = waits.then(|| computer.update(cx, Computer::cover));
        }
        let is_stopping = match &self.stage {
            Stage::Checking => false,
            Stage::Building(build) => build.is_stopping,
            _ => {
                if let Some(report) = self.report.take() {
                    report.end(self.ended(cx), cx);
                }
                return;
            }
        };
        let now = self.now(cx);
        // The start of a game waits in the same stage for a moment, and it is not in the list.
        if let Some(report) = &self.report {
            report.tell(now, cx);
            if is_stopping {
                report.stopping(cx);
            }
        }
    }

    fn now(&self, cx: &App) -> Now {
        if let Stage::Building(build) = &self.stage {
            let progress = build.progress.clone();
            return Now {
                percent: words::percent(&progress),
                step: Rc::new(move || words::progress(&progress)),
                can_stop: true,
            };
        }
        // Only the words of the check know which tools it waits for.
        let step = self.computer.read(cx).waits_for();
        Now {
            percent: None,
            step: step.map_or_else(
                || messages::words(Text::new("build.checking")),
                |words| Rc::new(move || words.clone()),
            ),
            can_stop: true,
        }
    }

    fn begins(&self, cx: &Context<Self>) -> Begin {
        let project = cx.weak_entity();
        Begin {
            title: messages::words(Text::new("build.title.building")),
            stopped_by_person: messages::words(Text::new("work.build.stopped_by_person")),
            stopped: messages::words(Text::new("build.title.cut_off")),
            of: Some(self.name()),
            project: Some(cx.entity_id()),
            stop: Rc::new(move |cx| {
                // The build ended with its window.
                drop(project.update(cx, Self::stop_build));
            }),
        }
    }

    fn ended(&self, cx: &Context<Self>) -> End {
        let (title, why): (Text, Words) = match &self.stage {
            Stage::Built | Stage::Playing(_) => {
                return End::Done {
                    title: messages::words(Text::new("build.title.built")),
                };
            }
            Stage::Failed(failure) => (
                Text::new("build.title.failed"),
                why_failed(failure.clone(), self.build.errors),
            ),
            Stage::PartsMissing => (
                card::title_of_what_is_missing(self, cx),
                messages::words(card::what_is_missing(self, cx)),
            ),
            Stage::Unheard => (
                Text::new("build.title.unheard"),
                messages::words(Text::new("build.unheard")),
            ),
            Stage::NotStarted(why) => {
                let why = why.clone();
                let says = move || words::not_started(&why).0;
                (Text::new("build.title.not_started"), Rc::new(says))
            }
            Stage::CutOff(AtWork::Build, why) => (
                words::cut_off(AtWork::Build),
                messages::words(words::trust_ended(*why)),
            ),
            _ => return End::Stopped,
        };
        let open = if matches!(self.stage, Stage::Failed(Failure::Code)) {
            problems::open()
        } else {
            Open { tab: "game".into() }
        };
        End::Failed {
            title: messages::words(title),
            why,
            way: Way::to(Text::new("work.show"), self.shows(open, cx)),
        }
    }

    /// Leads to a part of the project, also when its window was closed since then.
    pub(crate) fn shows(&self, open: Open, cx: &Context<Self>) -> Act {
        let project = cx.weak_entity();
        let folder = self.root.folder().to_owned();
        Rc::new(move |cx| {
            let window = project
                .upgrade()
                .and_then(|project| window_of(&project, cx));
            match window {
                Some(window) => tell(window, open.clone(), true, cx),
                None => opening::open_again(folder.clone(), cx),
            }
        })
    }

    /// Brings the list up to date about the scenes.
    pub(super) fn report_the_scenes(&mut self, cx: &mut Context<Self>) {
        let mut scenes = mem::take(&mut self.scenes);
        scenes.follow(self, cx);
        self.scenes = scenes;
    }

    /// Ends the wait for a scene, as a person asked. Its tab closes, also in a window that is not in front.
    pub(crate) fn stop_opening(&self, scene: &PathInProject, close: Close, cx: &mut Context<Self>) {
        self.scenes.stopping(scene, cx);
        let project = cx.entity();
        if let Some(window) = window_of(&project, cx) {
            tell(window, close, false, cx);
        }
    }
}

fn window_of(project: &Entity<Project>, cx: &mut App) -> Option<AnyWindowHandle> {
    projects::the(cx).read(cx).window_of(project)
}

/// Gives a command to the window of a project.
fn tell(window: AnyWindowHandle, command: impl Action, to_the_front: bool, cx: &mut App) {
    cx.defer(move |cx| {
        // Fails when the window closes at this moment.
        drop(window.update(cx, |_, window, cx| {
            if to_the_front {
                window.activate_window();
            }
            window.dispatch_action(Box::new(command), cx);
        }));
    });
}

fn why_failed(failure: Failure, errors: u64) -> Words {
    Rc::new(move || -> SharedString {
        if errors > 0 && matches!(failure, Failure::Code) {
            Text::new("work.build.errors").count(errors, &[])
        } else {
            words::failure(&failure).0
        }
    })
}
