// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The app as a process: its start, its orderly end, and later starts of it.
//!
//! [`begin`] does what has to happen before the first window. When a step fails, a person can
//! still work, so the app goes on and [`troubles`] says what is missing.

pub(crate) mod again;
mod asked;
mod end;
mod handed;
mod later;
mod parts;
#[cfg(unix)]
mod signals;
#[cfg(test)]
pub(crate) mod tests;
mod troubles;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process;
use std::sync::Arc;
use std::time::SystemTime;

use async_channel::{Receiver, Sender};
use gpui_kit::{App, Application};
use wrensmith_desktop::crash::CrashReports;
use wrensmith_desktop::logs::{LogOptions, Logs};
use wrensmith_desktop::run::{Run, RunId};
use wrensmith_desktop::start::{self, First, Incoming, Request, Start};
use wrensmith_desktop::{About, Clock};
use wrensmith_project::Folders;

use crate::window::places;
use crate::{layouts, preferences, projects, recovery};
#[cfg(test)]
pub(crate) use end::is_quitting;
pub(crate) use end::{fail, quit, quit_with, restart};
pub(crate) use later::come_forward;
use parts::Panics;
use troubles::Trouble;

const CLOCK: Clock = SystemTime::now;

/// As many as [`start`] handles at the same time.
const LATER_STARTS: usize = 16;

/// How often macOS can hand over something while the app still starts.
const HANDED: usize = 16;

/// What the start found out.
pub(crate) enum Beginning {
    /// This is the only app. It can open its windows.
    First(Box<Begun>),
    /// The app that runs already took over. This process has nothing left to do.
    HandedOver,
    /// The person looks for another version in place of this start.
    NotWanted,
    /// Another app runs and does not take over, so this process says so and ends.
    AlreadyOpen(AlreadyOpen),
}

/// Why the app that runs already did not take over.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AlreadyOpen {
    /// It did not answer in time.
    NoAnswer,
    /// It is of another version, which happens after an update.
    OtherVersion,
}

/// Everything that lives as long as the app.
pub(crate) struct Begun {
    folders: Option<Folders>,
    first: Option<First>,
    run: Option<Arc<Run>>,
    logs: Option<Logs>,
    /// The subscriber and the reports, which [`Begun::install`] gives to the process.
    install: Option<Box<dyn FnOnce() + Send>>,
    preferences: Option<preferences::Before>,
    places: Option<places::Before>,
    layouts: Option<layouts::Before>,
    again: Option<again::Before>,
    troubles: Vec<Trouble>,
    panics: Panics,
    heard: Receiver<Option<PathBuf>>,
    /// What this start was asked to open.
    request: Request,
    later: Receiver<Incoming>,
    /// What macOS hands to the app, which does not start it once more.
    hand: Sender<Vec<String>>,
    handed: Receiver<Vec<String>>,
}

/// Finds out whether the app runs already, and prepares its files.
///
/// `folders` is nothing when the system does not say where the home folder is.
pub(crate) fn begin(
    folders: Option<&Folders>,
    arguments: impl IntoIterator<Item = OsString>,
) -> Beginning {
    begin_when(folders, arguments, || true)
}

/// Does the same, and asks whether to go on when it is known that this is the only app, before anything else
/// that can fail.
pub(crate) fn begin_when(
    folders: Option<&Folders>,
    arguments: impl IntoIterator<Item = OsString>,
    goes_on: impl FnOnce() -> bool,
) -> Beginning {
    let request = asked::request(arguments.into_iter().map(PathBuf::from));
    let (sender, later) = async_channel::bounded(LATER_STARTS);
    let (panics, heard) = Panics::new();
    let (hand, handed) = async_channel::bounded(HANDED);
    let mut begun = Begun {
        folders: folders.cloned(),
        first: None,
        run: None,
        logs: None,
        install: None,
        preferences: None,
        places: None,
        layouts: None,
        again: None,
        troubles: Vec::new(),
        panics,
        heard,
        request,
        later,
        hand,
        handed,
    };
    let Some(folders) = folders else {
        begun.troubles.push(Trouble::NoHome);
        return Beginning::First(Box::new(begun));
    };
    // It waits on its own thread until the interface takes it.
    let hand_over = move |incoming| drop(sender.send_blocking(incoming));
    match start::start(
        folders,
        &begun.request,
        start::USUAL_LIMIT,
        later::allow_to_come_forward,
        hand_over,
    ) {
        Ok(Start::First(first)) => {
            if !goes_on() {
                return Beginning::NotWanted;
            }
            begun.first = Some(first);
        }
        Ok(Start::HandedOver { .. }) => return Beginning::HandedOver,
        Ok(Start::OtherVersion { .. }) => {
            return Beginning::AlreadyOpen(AlreadyOpen::OtherVersion);
        }
        // Starting anyway would give two apps that change the same project.
        Ok(_) => return Beginning::AlreadyOpen(AlreadyOpen::NoAnswer),
        Err(_) => begun.troubles.push(Trouble::SecondStart),
    }
    let id = RunId::new(CLOCK(), process::id());
    match Run::begin(folders, id.clone()) {
        Ok(run) => begun.run = Some(Arc::new(run)),
        Err(_) => begun.troubles.push(Trouble::NotNoticed),
    }
    begun.keep_logs(folders, &id);
    let places = places::Before::read(folders);
    if places.are_lost() {
        begun.troubles.push(Trouble::Places);
    }
    begun.places = Some(places);
    begun.layouts = Some(layouts::Before::read(folders));
    begun.preferences = Some(preferences::Before::read(folders));
    begun.again = again::Before::read(folders);
    Beginning::First(Box::new(begun))
}

impl Begun {
    fn keep_logs(&mut self, folders: &Folders, id: &RunId) {
        let about = about(folders);
        let options = LogOptions::new(folders.build());
        let (logs, subscriber) = Logs::open(folders, id, &about, options);
        let panics = self.panics.clone();
        let reports = CrashReports::new(folders, id, about, CLOCK)
            .with_logs(logs.flusher())
            .with_listener(move |report| panics.note(report));
        self.logs = Some(logs);
        self.install = Some(Box::new(move || {
            // NOTE: tracing::subscriber; it only fails when the process has one already.
            drop(tracing::subscriber::set_global_default(subscriber));
            Logs::hear_libraries();
            reports.install();
        }));
    }

    /// Lets the logs and the reports work for the whole process.
    ///
    /// It is a step of its own, because the tests of a program share these two.
    pub(crate) fn install(&mut self) {
        if let Some(install) = self.install.take() {
            install();
        }
        tracing::info!("the app starts");
        // The log could not be written when these happened.
        for trouble in &self.troubles {
            tracing::warn!(?trouble, "a part of the start failed");
        }
    }

    /// Hears which folders macOS hands to the app. Call it before the app runs.
    pub(crate) fn hear_folders(&self, application: &Application) {
        handed::hear(application, self.hand.clone());
    }

    /// Ends the app in an orderly way when the system asks for it with a signal.
    ///
    /// It is a step of its own too, because a signal goes to the whole process.
    pub(crate) fn hear_signals(&self, cx: &mut App) {
        #[cfg(unix)]
        signals::listen(self.run.clone(), cx);
        // Windows sends no signals, and tells GPUI about the end of the session.
        #[cfg(not(unix))]
        let _: (&Self, &mut App) = (self, cx);
    }

    /// Puts everything in its place before the first window opens. Call it after
    /// [`crate::start`].
    pub(crate) fn connect(self, cx: &mut App) {
        let Self {
            folders,
            first,
            run,
            logs,
            install: _,
            preferences,
            places,
            layouts,
            again,
            troubles,
            panics,
            heard,
            request,
            later,
            hand: _,
            handed,
        } = self;
        if let Some(before) = places {
            places::connect(before, cx);
        }
        if let Some(before) = preferences {
            preferences::connect(before, cx);
        }
        if let Some(before) = layouts {
            layouts::connect(before, cx);
        }
        let again_file = folders.as_ref().map(again::path);
        if let Some(folders) = folders {
            projects::connect(&folders, cx);
        }
        if let Some(before) = again {
            cx.set_global(before);
        }
        asked::open(&request, cx);
        later::listen(later, cx);
        handed::listen(handed, cx);
        parts::listen(panics, heard, cx);
        troubles::tell(troubles, logs.as_ref().map(Logs::flusher), cx);
        if let Some(run) = &run {
            recovery::look(Arc::clone(run), cx);
        }
        let kept = end::Kept {
            first,
            run,
            logs,
            again: again_file,
        };
        end::connect(kept, cx);
    }
}

/// Describes this program for the top of each log and report.
fn about(folders: &Folders) -> About {
    let system = sysinfo::System::long_os_version();
    About {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        build: folders.build(),
        system: format!(
            "{}, {}",
            system.as_deref().unwrap_or(std::env::consts::OS),
            std::env::consts::ARCH
        ),
    }
}
