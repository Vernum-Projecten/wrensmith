// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The build of a project, from the check of the computer to its end (FST-3).
//!
//! `wrensmith_build` works in threads of its own. This looks ten times a second what it has to
//! tell, and never waits for it.

use std::env::consts::EXE_SUFFIX;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::{App, Context, SharedString, SystemNotification};
use wrensmith_build::{
    Build, BuildEvent, BuildMessage, Failure, NotStarted, Outcome, Progress, Weight,
};
use wrensmith_process::{FindError, StartError};
use wrensmith_project::Foreign;
use wrensmith_project::trust::TrustEnded;

use super::Project;
use super::play::Playing;
use crate::language::Text;
use crate::{computer, tasks, tools};

/// How often to look what the build has to tell.
pub(super) const LOOK: Duration = Duration::from_millis(100);

/// So many events are taken at one look, so that a flood of warnings never holds the window.
const AT_ONCE: usize = 200;

/// So many messages are kept. The number of all of them is known too.
const MOST_MESSAGES: usize = 500;

/// How far the project is.
#[derive(Debug)]
pub(crate) enum Stage {
    /// Nobody trusts it, so nothing of it runs. With the reason when somebody did before.
    NotTrusted(Option<TrustEnded>),
    /// The app looks whether the computer has what a build needs.
    Checking,
    /// Something is missing. The build begins by itself when it is there.
    PartsMissing,
    Building(Running),
    Built,
    /// The game runs in its own window.
    Playing(Playing),
    /// The game ended with an error. These are its last words.
    Crashed(Foreign<String>),
    /// The game was built, and did not start.
    GameNotStarted(Why),
    /// The person stopped it. What is finished stays.
    Stopped,
    Failed(Failure),
    /// It ended, and nobody said whether the game is built.
    Unheard,
    /// It was at work, and ended because nobody can look into the folder of the project now.
    CutOff(AtWork, TrustEnded),
    NotStarted(Why),
}

/// A build that runs now.
#[derive(Debug)]
pub(crate) struct Running {
    /// Dropping it stops the build.
    build: Build,
    /// The Cargo that the person had chosen at the start, or nothing for the usual one.
    pub(super) cargo: Option<PathBuf>,
    pub(crate) progress: Progress,
    pub(crate) since: Instant,
    pub(crate) is_stopping: bool,
}

/// What worked in the folder of the project.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AtWork {
    Build,
    Game,
}

/// Why Cargo did not start.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Why {
    /// Nobody can look into the folder of the project now, and it can come back.
    Gone(TrustEnded),
    /// The folder of the project was moved, renamed or deleted.
    FolderGone,
    NoCargo,
    /// `cargo run` could not build it, or does not know which program is the game.
    Build(Failure),
    /// The app can start nothing. A message says why.
    NoPrograms,
    /// A person stopped the look at the tools in another window.
    NotLooked,
    /// The computer held up its start for too long. The next try can go well.
    HeldUp,
    /// Something else, in the words of the system.
    Other(SharedString),
}

/// What the build told so far, and what the person wants to see of it.
#[derive(Debug, Default)]
pub(super) struct Told {
    /// Whether the project has no finished game yet, also after a build that was stopped or failed.
    pub(super) is_first: bool,
    /// The program of the last good build, as Cargo named it.
    program: Option<PathBuf>,
    pub(super) messages: Vec<BuildMessage>,
    pub(super) errors: u64,
    pub(super) warnings: u64,
    /// The last words of Cargo.
    pub(super) details: Foreign<String>,
    pub(super) shows_details: bool,
    /// Whether the game starts when it is built.
    pub(super) runs_after: bool,
    /// The whole minutes that the window showed last.
    minutes: u64,
}

impl Project {
    /// Builds the game, as soon as the computer has what it needs.
    pub(crate) fn start_build(&mut self, cx: &mut Context<Self>) {
        if self.agreed.is_none() || self.game.is_none() {
            return;
        }
        self.let_go_of_the_build();
        self.report(cx);
        self.build = Told {
            shows_details: self.build.shows_details,
            program: self.build.program.take(),
            ..Told::default()
        };
        self.stage = Stage::Checking;
        self.report_a_build(cx);
        cx.notify();
        // A person can have stopped the last check.
        self.computer.update(cx, |computer, cx| {
            if !computer.is_checked() {
                computer.check(cx);
            }
        });
        self.the_computer_changed(cx);
    }

    /// Goes on when the check of the computer has an answer.
    pub(super) fn the_computer_changed(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.stage, Stage::Checking | Stage::PartsMissing) || self.work.is_some() {
            return;
        }
        let computer = self.computer.read(cx);
        if !computer.is_checked() {
            // Somebody stopped it on the page Setup, so no answer comes any more.
            if !computer.is_checking() && matches!(self.stage, Stage::Checking) {
                self.stage = Stage::NotStarted(Why::NotLooked);
                cx.notify();
            }
            return;
        }
        if computer.missing().is_empty() {
            self.run_cargo(cx);
        } else {
            self.stage = Stage::PartsMissing;
        }
        cx.notify();
    }

    fn run_cargo(&mut self, cx: &mut Context<Self>) {
        self.stage = Stage::Checking;
        // It also begins here, when somebody installed what was missing.
        self.report_a_build(cx);
        let programs = tools::programs(cx);
        let places = self.places_of_the_game();
        let was_built = tasks::on_own_thread(
            "look",
            move || places.iter().any(|place| place.is_file()),
            cx,
        );
        self.work = Some(cx.spawn(async move |this, cx| {
            let was_built = was_built.await;
            let programs = programs.await;
            let begun = this.update(cx, |this, cx| {
                this.build.is_first = !was_built;
                let (Some(agreed), Some(game)) = (&this.agreed, &this.game) else {
                    return false;
                };
                let cargo = programs.as_ref().and_then(tools::chosen_cargo);
                let build = programs.map(|programs| Build::start(&programs, &agreed.project, game));
                this.stage = match build {
                    None => Stage::NotStarted(Why::NoPrograms),
                    Some(Err(error)) => Stage::NotStarted(Why::Other(error.to_string().into())),
                    Some(Ok(build)) => Stage::Building(Running {
                        progress: build.progress(),
                        build,
                        cargo,
                        since: cx.background_executor().now(),
                        is_stopping: false,
                    }),
                };
                cx.notify();
                let runs = matches!(this.stage, Stage::Building(_));
                if runs {
                    this.runs_in_the_folder();
                }
                runs
            });
            // The window can close at any moment, and the build ends with it.
            let mut goes_on = begun.unwrap_or(false);
            while goes_on {
                cx.background_executor().timer(LOOK).await;
                goes_on = this.update(cx, super::Project::hear).unwrap_or(false);
            }
        }));
    }

    /// Returns where a finished game can be. Cargo puts it there last, so an unfinished build leaves none.
    fn places_of_the_game(&self) -> Vec<PathBuf> {
        // NOTE: <https://doc.rust-lang.org/cargo/reference/build-cache.html>. Cargo can be told to build elsewhere. It
        // names that place at the end of a good build, so only the first one after a start of the app is not known.
        let folder = self.root.folder().join("target").join("debug");
        let names = self.game.iter().flat_map(|game| &game.programs);
        let usual = names.map(|name| folder.join(format!("{}{EXE_SUFFIX}", name.raw())));
        usual.chain(self.build.program.clone()).collect()
    }

    /// Takes what the build told since the last look, and says whether it goes on.
    fn hear(&mut self, cx: &mut Context<Self>) -> bool {
        let Stage::Building(running) = &mut self.stage else {
            return false;
        };
        let mut outcome = None;
        let mut has_news = false;
        for _ in 0..AT_ONCE {
            match running.build.wait(Duration::ZERO) {
                None => break,
                Some(BuildEvent::Progress(progress)) => {
                    running.progress = progress;
                }
                Some(BuildEvent::Message(message)) => self.build.keep(message),
                Some(BuildEvent::Finished(end)) => {
                    outcome = Some(end);
                    break;
                }
            }
            has_news = true;
        }
        let details = running.build.details();
        if details != self.build.details {
            self.build.details = details;
            has_news = true;
        }
        let now = cx.background_executor().now();
        let minutes = running.minutes(now);
        if has_news || minutes != self.build.minutes {
            self.build.minutes = minutes;
            cx.notify();
        }
        let Some(outcome) = outcome else {
            return true;
        };
        self.build.errors = running.progress.errors;
        self.build.warnings = running.progress.warnings;
        // Cargo can be done before it hears that it has to stop.
        let is_stopping = running.is_stopping;
        if let Outcome::Succeeded {
            program: Some(program),
        } = &outcome
        {
            self.build.program = Some(program.clone());
        }
        self.stage = end(outcome, cx);
        // The game can start right after this, and the list tells about the build.
        self.report(cx);
        cx.notify();
        // The task ends after this, so other work may take its place.
        self.work = None;
        if self.build.runs_after && !is_stopping && matches!(self.stage, Stage::Built) {
            self.stage = Stage::Checking;
            self.play(cx);
        } else {
            self.tell_outside(cx);
            self.follow_the_folder(cx);
        }
        false
    }

    /// Asks the build to stop. The window says when it did.
    pub(crate) fn stop_build(&mut self, cx: &mut Context<Self>) {
        match &mut self.stage {
            Stage::Building(running) => {
                running.build.stop();
                running.is_stopping = true;
            }
            Stage::Checking | Stage::PartsMissing => {
                // It ends at once, and the list says that a person wanted it.
                if let Some(report) = &self.report {
                    report.stopping(cx);
                }
                self.work = None;
                self.stage = Stage::Stopped;
            }
            _ => return,
        }
        cx.notify();
    }

    /// Whether something runs or is about to.
    pub(crate) fn is_busy(&self) -> bool {
        matches!(self.stage, Stage::Building(_) | Stage::Checking)
    }

    /// Whether a build or a game runs that started with another Cargo than this one. Nothing stands for
    /// the usual one.
    pub(crate) fn runs_with_another_cargo(&self, now: Option<&Path>) -> bool {
        match &self.stage {
            Stage::Building(running) => running.cargo.as_deref() != now,
            Stage::Playing(playing) => playing.cargo.as_deref() != now,
            _ => false,
        }
    }

    /// Ends a build or the game without waiting for it, because its answer is not needed any more.
    pub(super) fn let_go_of_the_build(&mut self) {
        self.work = None;
        match self.stage {
            Stage::Building(_) => self.stage = Stage::Stopped,
            Stage::Playing(_) => self.stage = Stage::Built,
            _ => {}
        }
    }

    /// Tells the end of a build through the system, when the person works in another app.
    fn tell_outside(&self, cx: &App) {
        let body = match &self.stage {
            Stage::Built => Text::new("build.told.built"),
            Stage::Failed(_) => Text::new("build.told.failed"),
            Stage::Unheard => Text::new("build.title.unheard"),
            _ => return,
        };
        if cx.active_window().is_some() {
            return;
        }
        cx.show_system_notification(SystemNotification {
            tag: "build".into(),
            title: self.name(),
            body: body.into(),
            actions: Vec::new(),
        });
    }
}

impl Running {
    pub(super) fn minutes(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.since)
            .as_secs()
            .div_euclid(60)
    }
}

impl Told {
    /// Keeps a message, with the errors before the warnings.
    fn keep(&mut self, message: BuildMessage) {
        let place = match message.weight {
            Weight::Error => {
                let is_error = |one: &BuildMessage| one.weight == Weight::Error;
                self.messages.partition_point(is_error)
            }
            Weight::Warning => self.messages.len(),
        };
        self.messages.insert(place, message);
        self.messages.truncate(MOST_MESSAGES);
    }
}

fn end(outcome: Outcome, cx: &mut App) -> Stage {
    match outcome {
        Outcome::Succeeded { .. } => Stage::Built,
        Outcome::Stopped => Stage::Stopped,
        Outcome::Failed(failure) => Stage::Failed(failure),
        Outcome::Unheard => Stage::Unheard,
        Outcome::NotStarted(why) => Stage::NotStarted(why_not(why, cx)),
    }
}

/// Says why Cargo did not start, as far as a person can do something about it.
pub(super) fn why_not(why: NotStarted, cx: &mut App) -> Why {
    match why {
        // The look that follows asks in the window when the answer does not hold any more, see `folder`.
        NotStarted::TrustEnded(why) => Why::Gone(why),
        NotStarted::FolderGone => Why::FolderGone,
        NotStarted::Cargo(StartError::Find(FindError::ChosenIsNoProgram(file))) => {
            Why::Other(computer::chosen_does_not_start(&file))
        }
        NotStarted::Cargo(StartError::Find(_)) => Why::NoCargo,
        NotStarted::Cargo(StartError::NoAnswer(_)) => Why::HeldUp,
        NotStarted::Cargo(
            error @ (StartError::AppMoved | StartError::NotAsked | StartError::Closing),
        ) => {
            tools::tell_when_nothing_starts(&error, cx);
            Why::NoPrograms
        }
        other => Why::Other(with_its_cause(&other)),
    }
}

/// Writes an error of the system with the reason behind it, for a person who looks it up.
fn with_its_cause(error: &dyn std::error::Error) -> SharedString {
    let words = match error.source() {
        Some(cause) => format!("{error}: {cause}"),
        None => error.to_string(),
    };
    Foreign::from(words).to_string().into()
}
