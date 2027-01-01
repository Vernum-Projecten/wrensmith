// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks whether a file of an open scene changed.
//!
//! It compares the time and the size of each file twice a second. That works on every disk, also
//! on one in a network, where a system sends no messages about files. A look at the content comes
//! when the file is the same for two rounds, because another program may still be writing it.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::{self, Thread};
use std::time::{Duration, SystemTime};

use tracing::error;
use wrensmith_link::message::{PathInProject, UnixMillis};
use wrensmith_project::ProjectPath;
use wrensmith_scene::file::{Known, Look, ReadError, look};

use crate::bell::Bell;
use crate::open::Scenes;
use crate::read::describe;

/// The time between two rounds.
const ROUND: Duration = Duration::from_millis(500);

/// What a look at a file found.
pub(super) struct Seen {
    pub(super) path: PathInProject,
    /// The scene that was open then. Another project can have one with the same path.
    pub(super) number: u64,
    /// What the scene knew of its file then.
    pub(super) known: Known,
    pub(super) look: Result<Look, ReadError>,
    /// When the file was written last.
    pub(super) saved_at: Option<UnixMillis>,
}

/// The thread that looks. It rests while no scene is open.
#[derive(Default)]
pub(super) struct Watch {
    watched: Arc<Mutex<Vec<Watched>>>,
    running: Option<Running>,
}

struct Running {
    seen: Mutex<Receiver<Seen>>,
    thread: Thread,
}

struct Watched {
    path: PathInProject,
    number: u64,
    place: ProjectPath,
    known: Known,
    /// The state of the file at the last look at its content.
    looked: Option<State>,
    /// Its state in the last round.
    last: Option<State>,
}

/// What the system says about a file without reading it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    There {
        changed: Option<SystemTime>,
        length: u64,
    },
    Gone,
    /// The system does not say, so the content is asked for.
    Unknown,
}

impl State {
    fn of(place: &ProjectPath) -> Self {
        match place.about() {
            Ok(about) => Self::There {
                changed: about.changed,
                length: about.length,
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::Gone,
            Err(_) => Self::Unknown,
        }
    }

    fn saved_at(self) -> Option<UnixMillis> {
        match self {
            Self::There { changed, .. } => changed.and_then(UnixMillis::of),
            Self::Gone | Self::Unknown => None,
        }
    }
}

impl Watch {
    /// Watches the scenes that are open now, with what they know of their files.
    pub(super) fn follow(&mut self, scenes: &Scenes, bell: &Bell) {
        let mut watched = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        if scenes.is_empty() && watched.is_empty() {
            return;
        }
        let was_empty = watched.is_empty();
        watched.retain(|file| scenes.iter().any(|opened| opened.number == file.number));
        for opened in scenes.iter() {
            let known = opened.scene.known();
            match watched.iter_mut().find(|file| file.number == opened.number) {
                Some(file) if file.known == known => {}
                Some(file) => {
                    // What differed before can be right now, and the other way round.
                    (file.known, file.looked) = (known, None);
                }
                None => watched.push(Watched {
                    path: opened.path.clone(),
                    number: opened.number,
                    place: opened.place.clone(),
                    known,
                    looked: None,
                    last: None,
                }),
            }
        }
        let is_empty = watched.is_empty();
        drop(watched);
        if is_empty {
            return;
        }
        match &self.running {
            Some(running) if was_empty => running.thread.unpark(),
            Some(_) => {}
            None => self.running = begin(&self.watched, bell),
        }
    }

    pub(super) fn take(&mut self) -> Option<Seen> {
        let running = self.running.as_mut()?;
        running.seen.get_mut().ok()?.try_recv().ok()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(running) = &self.running {
            // The files are gone with this, and the thread ends when it finds none.
            self.watched = Arc::default();
            running.thread.unpark();
        }
    }
}

fn begin(watched: &Arc<Mutex<Vec<Watched>>>, bell: &Bell) -> Option<Running> {
    let (tell, seen) = channel();
    let (watched, bell) = (Arc::downgrade(watched), bell.clone());
    let started = thread::Builder::new()
        .name("scene files".to_owned())
        .spawn(move || work(&watched, &tell, &bell));
    match started {
        Ok(thread) => Some(Running {
            seen: Mutex::new(seen),
            thread: thread.thread().clone(),
        }),
        Err(error) => {
            error!(
                "the system gives no thread for the files: {}",
                describe(&error)
            );
            None
        }
    }
}

fn work(watched: &Weak<Mutex<Vec<Watched>>>, tell: &Sender<Seen>, bell: &Bell) {
    // It ends when the desk lets go of the list.
    while let Some(list) = watched.upgrade() {
        let to_look = round(&list);
        let is_empty = to_look.is_none();
        drop(list);
        for (path, number, place, known, saved_at) in to_look.into_iter().flatten() {
            let look = look(&place, &known);
            let seen = Seen {
                path,
                number,
                known,
                look,
                saved_at,
            };
            if tell.send(seen).is_err() {
                return;
            }
            bell.ring();
        }
        if is_empty {
            thread::park();
        } else {
            thread::park_timeout(ROUND);
        }
    }
}

type ToLook = Vec<(PathInProject, u64, ProjectPath, Known, Option<UnixMillis>)>;

/// Asks the system about each file, and returns the ones to read. Returns nothing when there are no
/// files.
fn round(watched: &Mutex<Vec<Watched>>) -> Option<ToLook> {
    let all = |watched: &Mutex<Vec<Watched>>| -> Vec<(u64, ProjectPath)> {
        let watched = watched.lock().unwrap_or_else(PoisonError::into_inner);
        let files = watched.iter();
        files
            .map(|file| (file.number, file.place.clone()))
            .collect()
    };
    let files = all(watched);
    if files.is_empty() {
        return None;
    }
    // A slow disk must not hold the lock, because the desk takes it in each round.
    let states: Vec<State> = files.iter().map(|(_, place)| State::of(place)).collect();
    let mut watched = watched.lock().unwrap_or_else(PoisonError::into_inner);
    let mut to_look = Vec::new();
    for ((number, place), state) in files.into_iter().zip(states) {
        let Some(file) = watched.iter_mut().find(|file| file.number == number) else {
            continue;
        };
        let is_still = file.last.replace(state) == Some(state);
        if is_still && file.looked != Some(state) {
            // Nobody knows when an unknown one changes, so it is asked for again each time.
            file.looked = (state != State::Unknown).then_some(state);
            let known = file.known.clone();
            to_look.push((file.path.clone(), number, place, known, state.saved_at()));
        }
    }
    Some(to_look)
}
