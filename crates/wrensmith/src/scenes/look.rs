// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks for the scenes on the disk, again and again while somebody can see the list.
//!
//! It reads only the names in the folders. The system could tell about new files too, and we do
//! not use that here: a Mac that builds a game loses most of these messages, and a disk on the
//! network has none. See `docs/research.md`.
//!
//! There is one thread for each list. A disk that is away can hold a question for minutes, and
//! then the next ones wait for it, so that no more threads hang on that disk.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use gpui_kit::{App, Task};
use wrensmith_link::message::PathInProject;
use wrensmith_project::{ProjectRoot, scenes};

use crate::tasks;

/// How long a person waits at most for a new scene in the list.
pub(super) const EVERY: Duration = Duration::from_secs(2);

/// The pause after a look is so many times longer than the look, so that a very large game costs
/// little too. A busy computer makes a look longer as well, so more than this makes the list late.
const REST: u32 = 5;

/// The pause is never longer than this.
const LONGEST_REST: Duration = Duration::from_secs(60);

/// What one look at the disk found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Found {
    pub(super) scenes: Vec<PathInProject>,
    /// Something could not be read, so a scene can be missing.
    pub(super) is_incomplete: bool,
}

/// Looks when somebody asks, until it is dropped.
pub(super) struct Look {
    asks: Sender<()>,
    /// Ends the pause.
    wakes: mpsc::SyncSender<()>,
    _work: Task<()>,
}

impl Look {
    /// Looks into the folder of a game now, and tells each time when something is different.
    pub(super) fn begin(folder: PathBuf, cx: &App) -> (Self, Receiver<Found>) {
        let (asks, asked) = async_channel::bounded(1);
        let (tells, found) = async_channel::bounded(1);
        let (wakes, woken) = mpsc::sync_channel(1);
        let look = Self {
            asks,
            wakes,
            _work: tasks::on_own_thread(
                "scenes",
                move || {
                    run(&folder, &asked, &woken, &tells, pause);
                },
                cx,
            ),
        };
        look.again();
        (look, found)
    }

    /// Looks once more, after the pause.
    pub(super) fn again(&self) {
        match self.asks.try_send(()) {
            // One that waits already stands for this one too.
            Ok(()) | Err(_) => {}
        }
    }

    /// Looks once more without a pause, because a person comes back and expects what is there now.
    pub(super) fn at_once(&self) {
        self.again();
        match self.wakes.try_send(()) {
            Ok(()) | Err(_) => {}
        }
    }
}

/// Returns how long to wait after a look that took this long.
fn pause(took: Duration) -> Duration {
    took.saturating_mul(REST).min(LONGEST_REST)
}

fn run(
    folder: &Path,
    asked: &Receiver<()>,
    woken: &mpsc::Receiver<()>,
    tells: &Sender<Found>,
    pause: fn(Duration) -> Duration,
) {
    let mut last: Option<Found> = None;
    while asked.recv_blocking().is_ok() {
        let start = Instant::now();
        let found = find(folder, last.as_ref());
        let took = start.elapsed();
        if last.as_ref() != Some(&found) {
            last = Some(found.clone());
            if tells.send_blocking(found).is_err() {
                return;
            }
        }
        // It ends early when somebody comes back, and when the list is gone.
        match woken.recv_timeout(pause(took)) {
            Ok(()) | Err(_) => {}
        }
    }
}

fn find(folder: &Path, last: Option<&Found>) -> Found {
    let Ok(game) = ProjectRoot::open(folder) else {
        return Found {
            scenes: Vec::new(),
            is_incomplete: true,
        };
    };
    let found = scenes::find(&game);
    let count = found.scenes.len();
    let mut scenes: Vec<_> = found
        .scenes
        .into_iter()
        // The engine cannot be asked for a name that is no text.
        .filter_map(|scene| PathInProject::new(&game.resolve(scene).ok()?).ok())
        .collect();
    let is_incomplete = found.incomplete || scenes.len() < count;
    if found.cut_short
        && let Some(last) = last
    {
        keep(&mut scenes, &last.scenes, &game);
    }
    Found {
        scenes,
        is_incomplete,
    }
}

/// Adds the scenes that an earlier look found and this one did not get to, when they are still there.
fn keep(scenes: &mut Vec<PathInProject>, earlier: &[PathInProject], game: &ProjectRoot) {
    let is_there = |scene: &PathInProject| {
        let file = scene.resolve(game);
        file.is_ok_and(|file| file.absolute().is_file())
    };
    let found: BTreeSet<_> = scenes.iter().cloned().collect();
    let left = earlier.iter().filter(|scene| !found.contains(*scene));
    scenes.extend(left.filter(|scene| is_there(scene)).cloned());
    scenes.sort();
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use std::{fs, thread};

    use wrensmith_project::ProjectRoot;

    use super::{find, keep, run};

    #[test]
    fn a_person_who_comes_back_does_not_wait_for_the_pause() {
        const PAUSE: Duration = Duration::from_secs(60);
        let game = tempfile::tempdir().unwrap();
        fs::create_dir_all(game.path().join("assets")).unwrap();
        let (asks, asked) = async_channel::bounded(1);
        let (tells, found) = async_channel::bounded(1);
        let (wakes, woken) = mpsc::sync_channel(1);
        let start = Instant::now();
        thread::scope(|scope| {
            let folder = game.path();
            scope.spawn(move || run(folder, &asked, &woken, &tells, |_| PAUSE));
            asks.send_blocking(()).unwrap();
            assert_eq!(found.recv_blocking().unwrap().scenes, []);
            fs::write(game.path().join("assets/new.bsn"), "").unwrap();
            asks.send_blocking(()).unwrap();
            wakes.send(()).unwrap();
            assert_eq!(found.recv_blocking().unwrap().scenes.len(), 1);
            // Closing the list ends the pause too.
            drop((asks, wakes));
        });
        assert!(start.elapsed() < PAUSE);
    }

    #[test]
    fn a_look_that_was_cut_short_keeps_what_is_still_there() {
        let around = tempfile::tempdir().unwrap();
        let assets = around.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        for name in ["a.bsn", "b.bsn", "gone.bsn"] {
            fs::write(assets.join(name), "").unwrap();
        }
        let before = find(around.path(), None);
        fs::remove_file(assets.join("gone.bsn")).unwrap();
        let game = ProjectRoot::open(around.path()).unwrap();
        let mut scenes = before.scenes.iter().skip(1).take(1).cloned().collect();
        keep(&mut scenes, &before.scenes, &game);
        assert_eq!(scenes, before.scenes[..2]);
    }
}
