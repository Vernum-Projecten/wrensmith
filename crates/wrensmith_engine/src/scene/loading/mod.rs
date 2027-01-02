// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The files that Bevy is reading, and the scene that wanted them.
//!
//! Nobody can stop a reader of Bevy. Each one keeps a thread until it is done, so one that never
//! ends is found by its time. A file also waits here until there is memory for what it unpacks to.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::future::poll_fn;
use std::io;
use std::pin::Pin;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use bevy::asset::io::{
    Reader, ReaderNotSeekableError, STACK_FUTURE_SIZE, SeekableReader, StackFuture, VecReader,
};
use bevy::tasks::futures_lite::AsyncRead;
use wrensmith_link::message::PathInProject;

use super::limits::Beyond;

/// How many files Bevy reads at the same time.
pub(crate) const FILE_THREADS: usize = 4;

/// After this time the user hears which file it is. The rest of the scene shows already.
pub(crate) const SLOW: Duration = Duration::from_secs(10);

/// How long a new scene waits when the files of the old one keep every thread. Starting the
/// engine again takes about as long as this.
const STUCK: Duration = Duration::from_secs(5);

/// The same when only some of them are surely of the old one. Files of the new scene can be large.
const STUCK_WITH_OTHERS: Duration = Duration::from_secs(10);

/// How much a reader unpacks in a second at the very least, 16 MiB. A large file gets as much more
/// time as it needs at this pace, also on a slow computer that does more at once.
const SLOWEST: u64 = 16 * 1024 * 1024;

/// Files above 64 MiB are read one after the other. What they unpack to is known only then, and a
/// system can keep the memory of the ones that have to wait for it.
const LARGE: u64 = 64 * 1024 * 1024;

/// How long a disk may give nothing. One that slept, or one on the network, takes some seconds.
const SILENT_DISK: Duration = Duration::from_secs(60);

/// How long a file waits for memory when no other file is read that could give some back. What
/// belonged to the scene before is gone by then.
const NO_ROOM: Duration = Duration::from_secs(3);

/// After so many drawings, what was in a file is on the graphics card.
const ON_THE_CARD: u8 = 3;

/// The same after this time, because an engine without a view draws nothing.
const NOT_DRAWN: Duration = Duration::from_secs(3);

/// What the watch of the engine waits for.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Signal {
    /// A file is read from now on, so it is time to look.
    Look,
    Stop,
}

/// Says whether the scene in the view still waits for a file.
type Waits = Arc<dyn Fn() -> bool + Send + Sync>;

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
    waits: Option<Waits>,
    files: BTreeMap<u64, File>,
    last_file: u64,
    /// How much more memory the engine may take. Nothing is known before the first look.
    room: Option<u64>,
    /// The pictures and other files that a model names. Bevy keeps the model when the next scene
    /// has it too, and then these belong to that scene as well.
    named: BTreeMap<String, BTreeSet<String>>,
    /// The files that are done, until the watch sees all that they take.
    done: Vec<Done>,
    watch: Option<Sender<Signal>>,
    /// The names of the files that were asked for, while somebody wants to know them.
    asked_for: Option<BTreeSet<String>>,
}

struct File {
    name: String,
    scene: Option<PathInProject>,
    turn: u64,
    began: Instant,
    told: bool,
    stage: Stage,
    /// The memory that it takes, as far as that is known.
    size: u64,
    /// The names of the files that its reader reads itself. Their size is part of this one.
    beside: BTreeSet<String>,
    /// Whether it is one of these for another file.
    is_counted: bool,
}

/// A file that its reader is done with. Its parts come to the graphics card in the next rounds, and
/// are there more than once for a moment.
struct Done {
    size: u64,
    since: Instant,
    /// How often the engine drew since.
    drawn: u8,
    /// Whether the look that goes on now sees all of it.
    is_seen: bool,
}

enum Stage {
    /// It waits for memory and has no thread. The time is the last one when others could still
    /// give some back.
    Waits {
        alone_since: Option<Instant>,
        waker: Waker,
    },
    /// The disk gives it, and gave something at this time.
    Read { last: Instant },
    /// The reader for its kind has it since this time.
    Unpacked { since: Instant },
}

impl File {
    const fn waits(&self) -> bool {
        matches!(self.stage, Stage::Waits { .. })
    }

    /// Whether it takes longer than a good file of its size, when a small one takes `usual`.
    fn is_late(&self, at: Instant, usual: Duration) -> bool {
        let (since, limit) = match self.stage {
            Stage::Waits { .. } => return false,
            Stage::Read { last } => (last, SILENT_DISK),
            Stage::Unpacked { since } => {
                let more = self.size.checked_div(SLOWEST).unwrap_or(0);
                (since, usual.saturating_add(Duration::from_secs(more)))
            }
        };
        at.saturating_duration_since(since) >= limit
    }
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

    /// Notes which scene is in the view, and the files that it names.
    ///
    /// Bevy goes on with a file that the scene before named too, so it belongs to both.
    pub(super) fn show(&self, scene: Option<PathInProject>, names: &BTreeSet<String>) {
        let mut now = self.now();
        now.shown = scene;
        now.turn = now.turn.saturating_add(1);
        now.since = Some(Instant::now());
        now.waits = None;
        now.takes_over(names);
    }

    /// Notes more files that the scene in the view names, after an edit.
    pub(super) fn add_names(&self, names: &BTreeSet<String>) {
        if !names.is_empty() {
            self.now().takes_over(names);
        }
    }

    /// Notes the name of each file that is asked for from now on.
    #[cfg(feature = "own")]
    pub(crate) fn listen(&self) {
        self.now().asked_for = Some(BTreeSet::new());
    }

    /// Returns these names, and notes no more of them.
    #[cfg(feature = "own")]
    pub(crate) fn heard(&self) -> BTreeSet<String> {
        self.now().asked_for.take().unwrap_or_default()
    }

    /// Forgets the models of a project that is closed.
    pub(super) fn forget_models(&self) {
        self.now().named.clear();
    }

    /// Takes the way to find out whether the scene in the view still waits for a file.
    pub(crate) fn ask_whether_it_waits(&self, waits: Waits) {
        self.now().waits = Some(waits);
    }

    /// Tells the watch from now on when it has to look.
    pub(crate) fn tell_watch(&self, watch: Sender<Signal>) {
        self.now().watch = Some(watch);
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
    pub(crate) fn begins(&self, name: String) -> Underway {
        let mut now = self.now();
        if let Some(asked_for) = &mut now.asked_for {
            asked_for.insert(name.clone());
        }
        now.last_file = now.last_file.saturating_add(1);
        let (number, scene, turn) = (now.last_file, now.shown.clone(), now.turn);
        let file = File {
            name,
            scene,
            turn,
            began: Instant::now(),
            told: false,
            stage: Stage::Read {
                last: Instant::now(),
            },
            size: 0,
            beside: BTreeSet::new(),
            is_counted: false,
        };
        if now.files.is_empty()
            && let Some(watch) = &now.watch
        {
            // The watch ends only with the engine.
            drop(watch.send(Signal::Look));
        }
        now.files.insert(number, file);
        Underway {
            loading: self.clone(),
            number,
        }
    }

    /// Whether the scene in the view waits for a file, also for one that no thread reads yet.
    pub(crate) fn scene_waits(&self) -> bool {
        let waits = self.now().waits.clone();
        // Bevy has a lock of its own for the answer.
        waits.is_some_and(|waits| waits())
    }

    pub(crate) fn is_reading(&self) -> bool {
        !self.now().files.is_empty()
    }

    /// Notes that the engine drew.
    pub(crate) fn drew(&self) {
        for done in &mut self.now().done {
            done.drawn = done.drawn.saturating_add(1);
        }
    }

    /// Notes that the watch looks at the memory now. What comes from here on may be missing in
    /// what it sees.
    pub(crate) fn look_begins(&self) {
        for done in &mut self.now().done {
            done.is_seen = done.drawn >= ON_THE_CARD || done.since.elapsed() >= NOT_DRAWN;
        }
    }

    /// Takes how much more memory the engine may have, and lets the files that wait ask again.
    pub(crate) fn look_ends(&self, room: u64) {
        let mut now = self.now();
        now.done.retain(|done| !done.is_seen);
        now.room = Some(room);
        let stages = now.files.values().map(|file| &file.stage);
        let wakers = stages.filter_map(|stage| match stage {
            Stage::Waits { waker, .. } => Some(waker.clone()),
            _ => None,
        });
        let wakers: Vec<Waker> = wakers.collect();
        drop(now);
        wakers.into_iter().for_each(Waker::wake);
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
        for file in files.filter(|file| !file.told && !file.waits() && file.turn == turn) {
            if at.saturating_duration_since(file.began) >= SLOW {
                file.told = tell(&file.name);
            }
        }
    }

    /// Finds files of an earlier view that never end and keep the one in the view waiting.
    ///
    /// A large file and a slow disk take their time, and nothing is lost while nobody waits.
    pub(crate) fn find_stuck(&self, at: Instant) -> Option<Stuck> {
        let now = self.now();
        let running = || now.files.values().filter(|file| !file.waits());
        let old: Vec<&File> = running().filter(|file| file.turn != now.turn).collect();
        // Some of the old files begin just after the view changed, and look like new ones.
        let limit = if old.len() >= FILE_THREADS {
            STUCK
        } else {
            STUCK_WITH_OTHERS
        };
        let mut waiting = now.files.values().filter(|file| file.waits());
        let is_held_up =
            running().count() >= FILE_THREADS || waiting.any(|file| file.turn == now.turn);
        let since = now.since?;
        if old.is_empty()
            || !is_held_up
            || at.saturating_duration_since(since) < limit
            || !running().all(|file| file.is_late(at, limit))
        {
            return None;
        }
        let stuck = Stuck {
            scene: old.iter().find_map(|file| file.scene.clone()),
            files: old.iter().map(|file| file.name.clone()).collect(),
        };
        let waits = now.waits.clone()?;
        // Bevy has a lock of its own for the answer.
        drop(now);
        waits().then_some(stuck)
    }
}

impl Now {
    /// Lets the files with these names, and what their models name, belong to the scene of now.
    fn takes_over(&mut self, names: &BTreeSet<String>) {
        let Self {
            files,
            named,
            shown,
            turn,
            ..
        } = self;
        let of_models = names.iter().filter_map(|name| named.get(name)).flatten();
        let names: BTreeSet<&String> = names.iter().chain(of_models).collect();
        for file in files.values_mut() {
            if names.contains(&file.name) {
                (file.scene, file.turn) = (shown.clone(), *turn);
            }
        }
    }

    /// Whether a file with this size has its place in memory now.
    ///
    /// What the others need counts as a whole, also the part that they have already. So few large
    /// files are unpacked at the same time when there is little left. A file that never ends has
    /// what it will ever have.
    fn has_room(&self, number: u64, size: u64, at: Instant) -> bool {
        let others = self.files.iter().filter(|(other, _)| **other != number);
        let others = others.map(|(_, file)| file);
        let others = others.filter(|file| !file.waits() && !file.is_late(at, STUCK_WITH_OTHERS));
        let others = others.fold(0, |all, file| file.size.saturating_add(all));
        let done = self.done.iter();
        let done = done.fold(0, |all, done| done.size.saturating_add(all));
        let all = others.saturating_add(done).saturating_add(size);
        self.room.is_none_or(|room| all <= room)
    }

    /// Whether the disk gives another large file now.
    fn is_reading_large(&self, number: u64, at: Instant) -> bool {
        let mut others = self.files.iter().filter(|(other, _)| **other != number);
        others.any(|(_, file)| {
            let is_read = matches!(file.stage, Stage::Read { .. });
            is_read && file.size > LARGE && !file.is_late(at, STUCK_WITH_OTHERS)
        })
    }

    /// Whether no other file can give memory back any more.
    fn is_alone(&self, number: u64, at: Instant) -> bool {
        let mut others = self.files.iter().filter(|(other, _)| **other != number);
        self.done.is_empty()
            && others.all(|(_, file)| file.waits() || file.is_late(at, STUCK_WITH_OTHERS))
    }

    fn ask_for_room(&mut self, number: u64, size: u64, waker: &Waker) -> Poll<Result<(), Beyond>> {
        let at = Instant::now();
        let mut names = self.files.values().filter(|file| !file.waits());
        let name = self.files.get(&number).map(|file| &file.name);
        let is_counted = name.is_some_and(|name| names.any(|file| file.beside.contains(name)));
        // The model that names it waits for it, and has the memory for both.
        let size = if is_counted { 0 } else { size };
        let is_next = size <= LARGE || !self.is_reading_large(number, at);
        let has_room = is_counted || (is_next && self.has_room(number, size, at));
        let is_alone = self.is_alone(number, at);
        let (turn, is_shown) = (self.turn, self.shown.is_some());
        let Some(file) = self.files.get_mut(&number) else {
            return Poll::Ready(Ok(()));
        };
        // Without a scene in the view the next one may come at once, and name this file too.
        if is_shown && file.turn != turn {
            return Poll::Ready(Err(Beyond::NotWanted));
        }
        if has_room {
            // The time of waiting is not the fault of the file.
            (file.began, file.size, file.is_counted) = (at, size, is_counted);
            file.stage = Stage::Read { last: at };
            return Poll::Ready(Ok(()));
        }
        let before = match file.stage {
            Stage::Waits { alone_since, .. } => alone_since,
            _ => None,
        };
        let alone_since = is_alone.then(|| before.unwrap_or(at));
        file.size = 0;
        file.stage = Stage::Waits {
            alone_since,
            waker: waker.clone(),
        };
        if alone_since.is_some_and(|since| at.saturating_duration_since(since) >= NO_ROOM) {
            return Poll::Ready(Err(Beyond::Memory { needs: size }));
        }
        Poll::Pending
    }
}

/// A file that is being read.
pub(crate) struct Underway {
    loading: Loading,
    number: u64,
}

impl Underway {
    /// Waits until the engine may take so many bytes for this file.
    ///
    /// Waiting keeps no thread. The readers that could give memory back need them.
    pub(super) async fn wait_for_room(&self, size: u64) -> Result<(), Beyond> {
        poll_fn(|context| {
            let mut now = self.loading.now();
            now.ask_for_room(self.number, size, context.waker())
        })
        .await
    }

    /// Notes that the disk gave a part of the file.
    pub(super) fn moves(&self) {
        if let Some(file) = self.loading.now().files.get_mut(&self.number) {
            file.stage = Stage::Read {
                last: Instant::now(),
            };
        }
    }

    /// Notes the files that this one names, and that Bevy reads later.
    pub(super) fn names(&self, files: BTreeSet<String>) {
        let mut now = self.loading.now();
        if let Some(asked_for) = &mut now.asked_for {
            asked_for.extend(files.iter().cloned());
        }
        let name = now.files.get(&self.number).map(|file| file.name.clone());
        if let Some(name) = name {
            now.named.insert(name, files);
        }
    }

    /// Hands the file to its reader when there is room for all that it makes of it. `beside` are
    /// the files that this reader reads too.
    pub(super) fn unpacks(&self, size: u64, beside: BTreeSet<String>) -> bool {
        let at = Instant::now();
        let mut now = self.loading.now();
        let has_room = now.has_room(self.number, size, at);
        let Some(file) = now.files.get_mut(&self.number) else {
            return true;
        };
        if !file.is_counted {
            if !has_room && size > file.size {
                return false;
            }
            file.size = size.max(file.size);
        }
        file.beside = beside;
        file.stage = Stage::Unpacked { since: at };
        true
    }
}

impl Drop for Underway {
    fn drop(&mut self) {
        let mut now = self.loading.now();
        if let Some(file) = now.files.remove(&self.number)
            && file.size > 0
        {
            now.done.push(Done {
                size: file.size,
                since: Instant::now(),
                drawn: 0,
                is_seen: false,
            });
        }
    }
}

/// The content of a file. Bevy keeps it until the reader for its kind is done with it.
pub(super) struct Content {
    bytes: VecReader,
    /// Whether a part of it was given away already.
    is_begun: bool,
    _underway: Underway,
}

impl Content {
    pub(super) const fn new(bytes: VecReader, underway: Underway) -> Self {
        Self {
            bytes,
            is_begun: false,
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
        let this = self.get_mut();
        this.is_begun = true;
        Pin::new(&mut this.bytes).poll_read(context, buffer)
    }
}

impl Reader for Content {
    fn read_to_end<'a>(
        &'a mut self,
        buffer: &'a mut Vec<u8>,
    ) -> StackFuture<'a, io::Result<usize>, STACK_FUTURE_SIZE> {
        // A copy would stay beside the one of the reader until it is done, and models are large.
        if buffer.is_empty() && !self.is_begun {
            *buffer = std::mem::take(&mut self.bytes.bytes);
            let length = buffer.len();
            return StackFuture::from(async move { Ok(length) });
        }
        self.bytes.read_to_end(buffer)
    }

    fn seekable(&mut self) -> Result<&mut dyn SeekableReader, ReaderNotSeekableError> {
        self.is_begun = true;
        self.bytes.seekable()
    }
}
