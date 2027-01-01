// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether this computer has what a game needs, and how to get what is missing (PRJ-3).
//!
//! The app looks once after its start, and again when a person asks for it. While something is
//! missing it also looks when a window comes to the front, because the person can have installed
//! it. The app installs nothing itself.
//!
//! - `report`: what the list of background work says about a check that takes long
//! - `view`: the page, and the same rows for a project that cannot be built
//! - `words`: how the app names a part and what is wrong with it

mod report;
#[cfg(test)]
mod tests;
mod view;
mod words;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::{
    App, AppContext, Context, Entity, Global, SharedString, Subscription, Task, Window, actions,
};
use wrensmith_build::computer::{Checked, Part, State, WhyUnknown, check, parts};
use wrensmith_project::System;

use crate::language::Text;
use crate::menus::{MenuName, Menus, Place};
use crate::messages::{self, Topic};
use crate::work::{LATE, Running};
use crate::{home, tasks, tools};

pub(crate) use report::Cover;
pub(crate) use view::{Page, rows, warning};
pub(crate) use words::{chosen_does_not_start, state};

actions!(
    wrensmith,
    [
        /// Shows whether this computer has what a game needs.
        ShowComputer,
        /// Looks again at the tools of this computer.
        CheckAgain,
    ]
);

/// What the app knows about the tools of this computer.
pub(crate) struct Computer {
    parts: Vec<Row>,
    /// The check that runs now.
    checks: Option<Checks>,
    /// Whether a person stopped the last check, so that the next build looks again.
    was_stopped: bool,
    /// Stands in the list of background work when the check takes long.
    report: Option<Running>,
    /// So many builds wait for the check, and each of them has a line that says so.
    covers: usize,
    /// Whether the app has all the variables that a terminal of the person has.
    knows_all: bool,
}

/// What a check waits for.
enum WaitsFor {
    /// The shell of the person, or the registry on Windows. It says where the tools are.
    TheEnvironment,
    TheTools,
}

/// A wait, and whether it takes longer than usual.
struct Waiting {
    waits_for: WaitsFor,
    is_late: bool,
    /// Sets `is_late` after a while.
    _clock: Task<()>,
}

/// A check of all parts. Dropping it ends the tools that did not answer yet.
struct Checks {
    _work: Task<()>,
    waiting: Waiting,
    goes_on: Arc<AtomicBool>,
}

impl Drop for Checks {
    fn drop(&mut self) {
        self.goes_on.store(false, Ordering::Release);
    }
}

/// One part of the list.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) part: Part,
    /// Nothing until the first answer. A new check keeps the last answer until it has another.
    pub(crate) found: Option<Checked>,
    pub(crate) is_checking: bool,
}

/// Whether nothing of this is surely missing, because the app only did not see it.
pub(crate) fn is_only_not_seen(missing: &[&Row]) -> bool {
    !missing.is_empty() && missing.iter().all(|row| row.is_not_seen())
}

struct TheComputer(Entity<Computer>);

impl Global for TheComputer {}

pub(crate) fn add_items(menus: &mut Menus) {
    menus.item(
        Place(MenuName::Tools, 10, 10),
        Text::new("menu.tools.computer"),
        ShowComputer,
    );
    menus.command(
        Place(MenuName::Tools, 10, 20),
        Text::new("computer.check_again"),
        CheckAgain,
    );
}

pub(crate) fn connect(cx: &mut App) {
    cx.on_action(|_: &ShowComputer, cx| home::show(home::Page::Computer, cx));
    cx.on_action(|_: &CheckAgain, cx| {
        home::show(home::Page::Computer, cx);
        the(cx).update(cx, Computer::check);
    });
}

/// Returns what is known about this computer, which every window shares.
pub(crate) fn the(cx: &mut App) -> Entity<Computer> {
    if let Some(TheComputer(computer)) = cx.try_global::<TheComputer>() {
        return computer.clone();
    }
    let system = tools::places(cx).map_or_else(System::current, |places| places.system);
    let computer = cx.new(|_| Computer {
        parts: parts(system)
            .iter()
            .map(|part| Row {
                part: *part,
                found: None,
                is_checking: false,
            })
            .collect(),
        checks: None,
        was_stopped: false,
        report: None,
        covers: 0,
        knows_all: true,
    });
    computer.update(cx, |_, cx| cx.observe_self(Computer::report).detach());
    cx.set_global(TheComputer(computer.clone()));
    computer
}

/// Looks again when a window comes to the front while something is missing.
pub(crate) fn look_again_with<V: 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
) -> Subscription {
    cx.observe_window_activation(window, |_, window, cx| {
        if window.is_window_active() {
            the(cx).update(cx, |computer, cx| {
                if computer.is_checked() && computer.lacks_something() {
                    computer.check(cx);
                }
            });
        }
    })
}

impl Computer {
    /// Looks again from the start, because the person chose another program.
    pub(crate) fn check_anew(&mut self, cx: &mut Context<Self>) {
        self.checks = None;
        self.check(cx);
    }

    /// Looks at every part, each in a task of its own. A check that runs already is enough.
    pub(crate) fn check(&mut self, cx: &mut Context<Self>) {
        if self.checks.is_some() {
            return;
        }
        let Some(places) = tools::places(cx) else {
            for row in &mut self.parts {
                row.found = Some(not_startable(row.part));
            }
            cx.notify();
            return;
        };
        self.was_stopped = false;
        let is_first = self.parts.iter().all(|row| row.found.is_none());
        let goes_on = Arc::new(AtomicBool::new(true));
        let listens = Arc::clone(&goes_on);
        for row in &mut self.parts {
            row.is_checking = true;
        }
        let wanted: Vec<_> = self.parts.iter().map(|row| row.part).collect();
        let programs = tools::programs(cx);
        let work = cx.spawn(async move |this, cx| {
            let programs = programs.await;
            if let Some(programs) = programs.clone() {
                // Someone installed a tool, and then the shell knows where it is.
                if !is_first && let Err(error) = programs.refresh() {
                    tracing::warn!(%error, "the environment was not asked again");
                }
                let ask = move || programs.wait_for_environment();
                let asked = cx.update(|cx| tasks::on_own_thread("environment", ask, cx));
                let is_complete = asked.await.is_complete();
                // Fails when the app ends.
                drop(this.update(cx, |this, cx| {
                    this.knows_all = is_complete;
                    if is_complete {
                        // The person repaired it, so the message about it is not true any more.
                        messages::withdraw(Topic::Environment, cx);
                    }
                }));
            }
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| {
                let waiting = Self::begin_to_wait(WaitsFor::TheTools, cx);
                if let Some(checks) = &mut this.checks {
                    checks.waiting = waiting;
                    cx.notify();
                }
            }));
            let checks: Vec<_> = wanted
                .into_iter()
                .map(|part| {
                    let (programs, places) = (programs.clone(), places.clone());
                    let listens = Arc::clone(&listens);
                    let goes_on = move || listens.load(Ordering::Acquire);
                    let look = move || {
                        programs.map_or_else(
                            || Some(not_startable(part)),
                            |programs| check(&programs, &places, part, &goes_on),
                        )
                    };
                    // A tool can take a minute, and GPUI has few threads for everything else.
                    let answer = cx.update(|cx| tasks::on_own_thread("check", look, cx));
                    let this = this.clone();
                    cx.spawn(async move |cx| {
                        // Nobody waits for one that was stopped.
                        let Some(found) = answer.await else {
                            return;
                        };
                        // Fails when the app ends.
                        drop(this.update(cx, |this, cx| this.answer(found, cx)));
                    })
                })
                .collect();
            for check in checks {
                check.await;
            }
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| {
                this.checks = None;
                cx.notify();
            }));
        });
        self.checks = Some(Checks {
            _work: work,
            waiting: Self::begin_to_wait(WaitsFor::TheEnvironment, cx),
            goes_on,
        });
        cx.notify();
    }

    fn begin_to_wait(waits_for: WaitsFor, cx: &Context<Self>) -> Waiting {
        let clock = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LATE).await;
            // Fails when the app ends.
            drop(this.update(cx, |this, cx| {
                if let Some(checks) = &mut this.checks {
                    checks.waiting.is_late = true;
                    cx.notify();
                }
            }));
        });
        Waiting {
            waits_for,
            is_late: false,
            _clock: clock,
        }
    }

    /// Stops the check, because the person does not want to wait. What it found already stays.
    pub(crate) fn stop(&mut self, cx: &mut Context<Self>) {
        if self.checks.take().is_none() {
            return;
        }
        self.was_stopped = true;
        for row in &mut self.parts {
            row.is_checking = false;
        }
        cx.notify();
    }

    pub(crate) fn is_checking(&self) -> bool {
        self.checks.is_some()
    }

    /// Says what the check waits for, once that takes long.
    pub(crate) fn waits_for(&self) -> Option<SharedString> {
        let waiting = self.checks.as_ref().map(|checks| &checks.waiting);
        let waiting = waiting.filter(|waiting| waiting.is_late)?;
        if matches!(waiting.waits_for, WaitsFor::TheEnvironment) {
            return Some(if cfg!(windows) {
                Text::new("computer.waits_for_windows").into()
            } else {
                Text::new("computer.waits_for_the_shell").into()
            });
        }
        let rows = self.parts.iter().filter(|row| row.is_checking);
        let names: Vec<String> = rows
            .map(|row| SharedString::from(words::name(row.part)).to_string())
            .collect();
        Some(Text::new("computer.waits_for").with(&[("names", &names.join(", "))]))
    }

    fn answer(&mut self, found: Checked, cx: &mut Context<Self>) {
        note(&found);
        if let Some(row) = self.parts.iter_mut().find(|row| row.part == found.part) {
            row.found = Some(found);
            row.is_checking = false;
            cx.notify();
        }
    }

    /// Remembers whether a tool can be there and still not be found. An answer that is complete
    /// again is worth another look.
    pub(crate) fn know_all(&mut self, knows_all: bool, cx: &mut Context<Self>) {
        let is_better = knows_all && !self.knows_all;
        self.knows_all = knows_all;
        cx.notify();
        if is_better && self.lacks_something() {
            self.check(cx);
        }
    }

    /// Says that a part can work in a terminal all the same, when that is so.
    pub(crate) fn doubt(&self) -> Option<Text> {
        // Git is not needed for a build, and it can be there unseen too.
        let is_not_seen = self.parts.iter().any(Row::is_not_seen);
        (is_not_seen || (!self.knows_all && !self.missing().is_empty())).then(|| {
            if cfg!(windows) {
                Text::new("computer.doubt_on_windows")
            } else {
                Text::new("computer.doubt")
            }
        })
    }

    pub(crate) fn rows(&self) -> &[Row] {
        &self.parts
    }

    /// Whether a person stopped the last check.
    pub(crate) fn was_stopped(&self) -> bool {
        self.was_stopped
    }

    /// Whether every part has an answer of the last check, and none runs.
    pub(crate) fn is_checked(&self) -> bool {
        self.checks.is_none()
            && !self.was_stopped
            && self.parts.iter().all(|row| row.found.is_some())
    }

    /// Returns what a build cannot go on without. The build would not find it either. A part that gave no
    /// answer can work, so it is not among them, and the build finds out.
    pub(crate) fn missing(&self) -> Vec<&Row> {
        let rows = self.parts.iter();
        rows.filter(|row| row.part.is_needed() && row.is_missing())
            .collect()
    }

    fn lacks_something(&self) -> bool {
        self.parts.iter().any(|row| !row.is_fine())
    }
}

/// Writes down what a check found, for somebody who looks why a build does not work. A path can hold a name,
/// so none goes into the log.
fn note(found: &Checked) {
    let part = found.part;
    match &found.state {
        State::Found(version) => {
            let version = version.as_deref().unwrap_or("none");
            tracing::info!(?part, version, "a tool was found");
        }
        State::TooOld { found, .. } => tracing::info!(?part, version = %found, "a tool is too old"),
        State::Missing(_) => tracing::info!(?part, "a tool is missing"),
        State::NotSeen(_) => {
            tracing::info!(?part, "a tool was not found, and not all folders are known");
        }
        State::NotUsed => tracing::info!(?part, "a tool is not used"),
        State::Unknown(_) => tracing::info!(?part, "a tool gave no answer"),
    }
}

impl Row {
    fn state(&self) -> Option<&State> {
        self.found.as_ref().map(|found| &found.state)
    }

    fn is_missing(&self) -> bool {
        matches!(
            self.state(),
            Some(
                State::Missing(_)
                    | State::NotSeen(_)
                    | State::TooOld { .. }
                    // The tool is there, and does nothing until the person did something.
                    | State::Unknown(
                        WhyUnknown::LicenceOfXcode
                            | WhyUnknown::NoToolchain
                            | WhyUnknown::GaveAnError(_)
                            | WhyUnknown::ChosenDoesNotStart(_)
                    )
            )
        )
    }

    /// Whether it was not found, and can be there all the same.
    pub(crate) fn is_not_seen(&self) -> bool {
        matches!(self.state(), Some(State::NotSeen(_)))
    }

    /// Whether it is a program that the person chose, and that is gone or does not start.
    pub(crate) fn is_chosen_and_gone(&self) -> bool {
        matches!(
            self.state(),
            Some(State::Unknown(WhyUnknown::ChosenDoesNotStart(_)))
        )
    }

    fn is_fine(&self) -> bool {
        matches!(self.state(), Some(State::Found(_) | State::NotUsed))
    }
}

/// The answer when the app can start no program at all. A message says why.
fn not_startable(part: Part) -> Checked {
    Checked {
        part,
        state: State::Unknown(WhyUnknown::NotStarted(None)),
        help: Vec::new(),
    }
}
