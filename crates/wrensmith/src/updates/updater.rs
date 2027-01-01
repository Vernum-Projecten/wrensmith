// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use wrensmith_process::Programs;
use wrensmith_project::Folders;
use wrensmith_project::settings::TEST_VERSIONS;
use wrensmith_update::{
    Asked, Keeper, Next, Problem, Setup, Source, State, TEAM, TRIAL, Updates, Version,
};

use crate::preferences::Before;

/// Looks for a new version and installs it. The app has [`Updates`], and a check of the app can have
/// something that asks nobody.
///
/// Each method returns at once, except [`Updater::put_in_place`].
pub trait Updater: Send + Sync {
    /// Returns what is known now.
    fn state(&self) -> State;
    /// Returns who looks after this copy of the app.
    fn keeper(&self) -> Keeper;
    /// Returns when it last read which versions there are.
    fn last_checked(&self) -> Option<SystemTime>;
    /// Says whether the app may ask again by itself.
    fn is_due(&self, now: SystemTime) -> bool;
    /// Notes that a person has seen the present state.
    fn was_seen(&self);
    /// Asks for the newest version.
    fn check(&self, asked: Asked, now: SystemTime);
    /// Says whether test versions count from now on.
    fn take_test_versions(&self, takes: bool);
    /// Gets the version on offer ready.
    fn download(&self);
    /// Stops the download.
    fn stop(&self);
    /// Does not tell about this version again.
    fn skip(&self);
    /// Tells about this version again after a day.
    fn remind_later(&self, now: SystemTime);
    /// Installs a version that is ready, as the last thing before the app ends.
    ///
    /// # Errors
    ///
    /// Returns a [`Problem`] when the system refuses.
    fn put_in_place(&self, next: Next) -> Result<Option<PathBuf>, Arc<Problem>>;
    /// Returns where this copy of the app stands, to start it again. Only a copy that can replace itself
    /// knows it.
    fn installed(&self) -> Option<PathBuf>;
}

impl Updater for Updates {
    fn state(&self) -> State {
        Self::state(self)
    }

    fn keeper(&self) -> Keeper {
        Self::keeper(self)
    }

    fn last_checked(&self) -> Option<SystemTime> {
        Self::last_checked(self)
    }

    fn is_due(&self, now: SystemTime) -> bool {
        Self::is_due(self, now)
    }

    fn was_seen(&self) {
        Self::was_seen(self);
    }

    fn check(&self, asked: Asked, now: SystemTime) {
        Self::check(self, asked, now);
    }

    fn take_test_versions(&self, takes: bool) {
        Self::take_test_versions(self, takes);
    }

    fn download(&self) {
        Self::download(self);
    }

    fn stop(&self) {
        Self::stop(self);
    }

    fn skip(&self) {
        Self::skip(self);
    }

    fn remind_later(&self, now: SystemTime) {
        Self::remind_later(self, now);
    }

    fn put_in_place(&self, next: Next) -> Result<Option<PathBuf>, Arc<Problem>> {
        Self::put_in_place(self, next)
    }

    fn installed(&self) -> Option<PathBuf> {
        Self::installed(self).map(ToOwned::to_owned)
    }
}

/// Hears each new state, from any thread.
pub type Tell = Box<dyn Fn(&State) + Send + Sync>;

type Open = dyn Fn(Arc<Programs>, Tell) -> Arc<dyn Updater> + Send + Sync;

/// Makes the [`Updater`] once the app can start programs. It runs in the background.
#[derive(Clone)]
pub struct NewUpdater(Arc<Open>);

impl fmt::Debug for NewUpdater {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("NewUpdater")
    }
}

impl NewUpdater {
    /// Takes the function that makes it.
    pub fn new(
        open: impl Fn(Arc<Programs>, Tell) -> Arc<dyn Updater> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(open))
    }

    /// Returns the one that asks GitHub. Nothing comes back when nobody knows which version this is.
    pub(crate) fn of_wrensmith(folders: &Folders) -> Option<Self> {
        let version: Version = env!("CARGO_PKG_VERSION").parse().ok()?;
        let folders = folders.clone();
        Some(Self::new(move |programs, tell| {
            // What a person changes from now on comes through the updater.
            let has_tests = Before::read(&folders).says(&TEST_VERSIONS);
            let setup = Setup {
                source: Source::of_wrensmith(has_tests),
                version: version.clone(),
                folders: folders.clone(),
                installed: None,
                team: Some(TEAM.to_owned()),
                trial: TRIAL,
                programs,
            };
            Arc::new(Updates::open(setup, tell))
        }))
    }

    pub(super) fn open(&self, programs: Arc<Programs>, tell: Tell) -> Arc<dyn Updater> {
        (self.0)(programs, tell)
    }
}
