// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files that Bevy is reading, and the scene that wanted them.
//!
//! Nobody can stop a reader of Bevy. Each one keeps a thread until it is done, so one that never
//! ends is found by its time.

use std::collections::BTreeMap;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use bevy::asset::io::{
    Reader, ReaderNotSeekableError, STACK_FUTURE_SIZE, SeekableReader, StackFuture, VecReader,
};
use bevy::tasks::futures_lite::AsyncRead;
use wrensmith_link::message::PathInProject;

/// How many files Bevy reads at the same time.
pub(crate) const FILE_THREADS: usize = 4;

/// After this time the user hears which file it is. The rest of the scene shows already.
pub(crate) const SLOW: Duration = Duration::from_secs(10);

/// How long a new scene waits when the files of the old one keep every thread. Starting the
/// engine again takes about as long as this.
const STUCK: Duration = Duration::from_secs(5);

/// The same when only some of them are surely of the old one. Files of the new scene can be large.
const STUCK_WITH_OTHERS: Duration = Duration::from_secs(10);

/// How long a file may go on after its scene is gone. It costs a core of the computer.
const FORGOTTEN: Duration = Duration::from_secs(60);

/// What the engine loads now. All its threads share it.
#[derive(Clone, Default)]
pub(crate) struct Loading(Arc<Mutex<Now>>);

#[derive(Default)]
struct Now {
    /// The scene in the view.
    shown: Option<PathInProject>,
    /// The scene whose text is being read.
    next: Option<PathInProject>,
    /// How often the view changed, and when it last did.
    turn: u64,
    since: Option<Instant>,
    files: BTreeMap<u64, File>,
    last_file: u64,
}

struct File {
    name: String,
    scene: Option<PathInProject>,
    turn: u64,
    began: Instant,
    told: bool,
}

/// Files that no longer belong to the view and keep their threads.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct Stuck {
    pub(crate) scene: Option<PathInProject>,
    pub(crate) files: Vec<String>,
}

impl Loading {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes which scene is in the view.
    pub(super) fn show(&self, scene: Option<PathInProject>) {
        let mut now = self.now();
        now.shown = scene;
        now.turn = now.turn.saturating_add(1);
        now.since = Some(Instant::now());
    }

    /// Does the work of reading a scene, and knows meanwhile which one it is.
    pub(crate) fn read_scene<T>(&self, scene: &PathInProject, work: impl FnOnce() -> T) -> T {
        self.now().next = Some(scene.clone());
        let read = work();
        let mut now = self.now();
        // A question that was taken back leaves its thread behind, and another scene can follow.
        if now.next.as_ref() == Some(scene) {
            now.next = None;
        }
        read
    }

    /// Notes a file that is read from now on. It is done when the return value is dropped.
    pub(super) fn begins(&self, name: String) -> Underway {
        let mut now = self.now();
        now.last_file = now.last_file.saturating_add(1);
        let (number, scene, turn) = (now.last_file, now.shown.clone(), now.turn);
        let file = File {
            name,
            scene,
            turn,
            began: Instant::now(),
            told: false,
        };
        now.files.insert(number, file);
        Underway {
            loading: self.clone(),
            number,
        }
    }

    /// Returns the scene in the view, also while the main loop is busy.
    pub(crate) fn shown(&self) -> Option<PathInProject> {
        self.now().shown.clone()
    }

    /// Returns the scene that probably takes the memory, and the files that are being read.
    ///
    /// That is the one whose text is read or the one in the view. Only when nothing but files of
    /// an earlier scene are read, it is that one.
    pub(crate) fn hungry(&self) -> (Option<PathInProject>, Vec<String>) {
        let now = self.now();
        let is_old = |file: &&File| file.turn != now.turn;
        let old = now.files.values().find(is_old);
        let old = old.filter(|_| now.files.values().all(|file| is_old(&file)));
        let shown = || old.map_or_else(|| now.shown.clone(), |old| old.scene.clone());
        let files = now.files.values().map(|file| file.name.clone());
        (now.next.clone().or_else(shown), files.collect())
    }

    /// Tells about each file of the view that takes long. `tell` returns whether the app took it.
    pub(crate) fn tell_slow(&self, at: Instant, mut tell: impl FnMut(&str) -> bool) {
        let mut now = self.now();
        let turn = now.turn;
        let files = now.files.values_mut();
        for file in files.filter(|file| !file.told && file.turn == turn) {
            if at.saturating_duration_since(file.began) >= SLOW {
                file.told = tell(&file.name);
            }
        }
    }

    /// Finds files of an earlier view that the engine cannot get rid of.
    pub(crate) fn find_stuck(&self, at: Instant) -> Option<Stuck> {
        let now = self.now();
        let waited = |since: Instant| at.saturating_duration_since(since);
        let old: Vec<&File> = now
            .files
            .values()
            .filter(|file| file.turn != now.turn)
            .collect();
        // Some of the old files begin just after the view changed, and look like new ones.
        let limit = if old.len() >= FILE_THREADS {
            STUCK
        } else {
            STUCK_WITH_OTHERS
        };
        let is_blocked = now.shown.is_some()
            && !old.is_empty()
            && now.files.len() >= FILE_THREADS
            && now.files.values().all(|file| waited(file.began) >= limit)
            && now.since.is_some_and(|since| waited(since) >= limit);
        let is_forgotten = old.iter().any(|file| waited(file.began) >= FORGOTTEN);
        (is_blocked || is_forgotten).then(|| Stuck {
            scene: old.iter().find_map(|file| file.scene.clone()),
            files: old.iter().map(|file| file.name.clone()).collect(),
        })
    }
}

/// A file that is being read.
pub(super) struct Underway {
    loading: Loading,
    number: u64,
}

impl Drop for Underway {
    fn drop(&mut self) {
        self.loading.now().files.remove(&self.number);
    }
}

/// The content of a file. Bevy keeps it until the reader for its kind is done with it.
pub(super) struct Content {
    bytes: VecReader,
    _underway: Underway,
}

impl Content {
    pub(super) const fn new(bytes: VecReader, underway: Underway) -> Self {
        Self {
            bytes,
            _underway: underway,
        }
    }
}

impl AsyncRead for Content {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().bytes).poll_read(context, buffer)
    }
}

impl Reader for Content {
    fn read_to_end<'a>(
        &'a mut self,
        buffer: &'a mut Vec<u8>,
    ) -> StackFuture<'a, io::Result<usize>, STACK_FUTURE_SIZE> {
        self.bytes.read_to_end(buffer)
    }

    fn seekable(&mut self) -> Result<&mut dyn SeekableReader, ReaderNotSeekableError> {
        self.bytes.seekable()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use wrensmith_link::message::PathInProject;

    use super::{FILE_THREADS, FORGOTTEN, Loading, SLOW, STUCK, STUCK_WITH_OTHERS};

    fn scene(name: &str) -> PathInProject {
        name.to_owned().try_into().expect("a path")
    }

    #[test]
    fn a_slow_file_is_told_once() {
        let loading = Loading::default();
        loading.show(Some(scene("a.bsn")));
        let _slow = loading.begins("slow".to_owned());
        drop(loading.begins("quick".to_owned()));
        let start = Instant::now();
        let told = |at, takes| {
            let mut told = Vec::new();
            loading.tell_slow(at, |name| {
                told.push(name.to_owned());
                takes
            });
            told
        };
        assert_eq!(told(start, true).len(), 0);
        let late = start + SLOW;
        assert_eq!(told(late, false), ["slow"]);
        assert_eq!(told(late, true), ["slow"], "the app did not take it before");
        assert_eq!(told(late, true).len(), 0);
        assert_eq!(loading.find_stuck(late + FORGOTTEN), None, "it is wanted");
    }

    #[test]
    fn old_files_do_not_keep_a_new_scene_waiting() {
        let loading = Loading::default();
        loading.show(Some(scene("a.bsn")));
        let mut old: Vec<_> = (0..FILE_THREADS)
            .map(|file| loading.begins(file.to_string()))
            .collect();
        loading.show(None);
        let start = Instant::now();
        assert_eq!(loading.find_stuck(start + STUCK), None, "nothing waits");
        loading.show(Some(scene("b.bsn")));
        assert_eq!(loading.find_stuck(start), None, "they may still end");
        let at = Instant::now() + STUCK;
        let stuck = loading.find_stuck(at).expect("they are stuck");
        assert_eq!((stuck.scene, stuck.files.len()), (Some(scene("a.bsn")), 4));
        assert_eq!(loading.hungry().0, Some(scene("a.bsn")));
        assert_eq!(loading.shown(), Some(scene("b.bsn")));
        old.pop();
        assert_eq!(loading.find_stuck(at), None, "there is a free thread");
        old.push(loading.begins("late".to_owned()));
        assert_eq!(loading.hungry().0, Some(scene("b.bsn")));
        assert_eq!(loading.find_stuck(at), None, "this one may be new");
        let later = Instant::now() + STUCK_WITH_OTHERS;
        assert!(loading.find_stuck(later).is_some());
        let much_later = at + FORGOTTEN;
        assert!(loading.find_stuck(much_later).is_some(), "it costs a core");
        old.clear();
        assert_eq!(loading.find_stuck(much_later), None);
        assert_eq!(loading.hungry(), (Some(scene("b.bsn")), Vec::new()));
        loading.read_scene(&scene("c.bsn"), || {
            assert_eq!(loading.hungry().0, Some(scene("c.bsn")));
        });
    }
}
