// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Finds the scenes in a scene whose files changed after they were read.
//!
//! It compares the time and the size of each one twice a second, as the app does for the open scenes. The watcher of
//! Bevy loses changes on a busy computer, see `docs/research.md`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::Duration;

use bevy::asset::io::AssetReaderError;
use tracing::error;
use wrensmith_project::About;

use super::files::{Files, Shared};

/// The time between two rounds.
const ROUND: Duration = Duration::from_millis(500);

/// The scenes that were read, with what the system said about each one just before.
#[derive(Default)]
pub(super) struct Read(Mutex<Now>);

#[derive(Default)]
struct Now {
    files: BTreeMap<PathBuf, Seen>,
    changed: Vec<PathBuf>,
    is_watched: bool,
}

#[derive(Clone, Copy)]
struct Seen {
    read: State,
    last: State,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum State {
    There(About),
    Gone,
    /// The disk does not say, such as one in a network that is away. That is no change.
    Unknown,
}

impl Read {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn forget(&self) {
        let mut now = self.now();
        now.files.clear();
        now.changed.clear();
    }
}

impl Files {
    /// Says how a file is now.
    pub(super) fn state_of(&self, path: &Path) -> State {
        let about = self.find(path).and_then(|place| Ok(place.about()?));
        match about {
            Ok(about) => State::There(about),
            Err(AssetReaderError::NotFound(_)) => State::Gone,
            Err(AssetReaderError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                State::Gone
            }
            Err(_) => State::Unknown,
        }
    }

    /// Watches a scene that is read now.
    pub(super) fn watch(&self, path: &Path, read: State) {
        let mut now = self.shared().read.now();
        // One that is known already stays, because other scenes in the view can still have what was read then.
        let seen = Seen { read, last: read };
        let known = now.files.entry(path.to_owned()).or_insert(seen);
        // Nobody could read it this time, so it counts as changed when the disk answers again.
        if read == State::Unknown {
            known.read = read;
        }
        if !now.is_watched {
            let files = self.downgrade();
            let started = thread::Builder::new()
                .name("scenes in scenes".to_owned())
                .spawn(move || work(&files));
            now.is_watched = started.is_ok();
            if let Err(error) = started {
                error!(%error, "the system gives no thread for the scenes in scenes");
            }
        }
    }

    /// Takes the scenes that are different now.
    pub(super) fn take_changed(&self) -> Vec<PathBuf> {
        std::mem::take(&mut self.shared().read.now().changed)
    }

    fn look_for_changes(&self) {
        let read = &self.shared().read;
        // The disk can take long, and a reader must not wait for that.
        let files: Vec<PathBuf> = read.now().files.keys().cloned().collect();
        let states = files.into_iter().map(|path| (self.state_of(&path), path));
        let states: Vec<(State, PathBuf)> = states.collect();
        let mut now = read.now();
        for (state, path) in states {
            let Some(seen) = now.files.get_mut(&path) else {
                continue;
            };
            // Another program can still be writing it, so it has to be the same for two rounds.
            let is_done = std::mem::replace(&mut seen.last, state) == state;
            if is_done && state != seen.read && state != State::Unknown {
                seen.read = state;
                now.changed.push(path);
            }
        }
        let is_new = !now.changed.is_empty();
        drop(now);
        if is_new {
            self.have_news();
        }
    }
}

/// Goes on until the engine lets go of its files.
fn work(files: &Weak<Shared>) {
    loop {
        thread::sleep(ROUND);
        let Some(files) = Files::upgrade(files) else {
            return;
        };
        files.look_for_changes();
    }
}
