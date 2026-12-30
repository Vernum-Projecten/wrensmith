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

use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use gpui_kit::{App, Task};
use wrensmith_link::message::PathInProject;
use wrensmith_project::{ProjectRoot, scenes};

use crate::tasks;

/// How long a person waits at most for a new scene in the list.
pub(super) const EVERY: Duration = Duration::from_secs(2);

/// The pause after a look is so many times longer than the look, so that a very large game costs
/// little too.
const REST: u32 = 50;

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
    _work: Task<()>,
}

impl Look {
    /// Looks into the folder of a game now, and tells each time when something is different.
    pub(super) fn begin(folder: PathBuf, cx: &App) -> (Self, Receiver<Found>) {
        let (asks, asked) = async_channel::bounded(1);
        let (tells, found) = async_channel::bounded(1);
        let look = Self {
            asks,
            _work: tasks::on_own_thread("scenes", move || run(&folder, &asked, &tells), cx),
        };
        look.again();
        (look, found)
    }

    /// Looks once more.
    pub(super) fn again(&self) {
        match self.asks.try_send(()) {
            // One that waits already stands for this one too.
            Ok(()) | Err(_) => {}
        }
    }
}

fn run(folder: &Path, asked: &Receiver<()>, tells: &Sender<Found>) {
    let mut last = None;
    while asked.recv_blocking().is_ok() {
        let start = Instant::now();
        let found = find(folder);
        let took = start.elapsed();
        if last.as_ref() != Some(&found) {
            last = Some(found.clone());
            if tells.send_blocking(found).is_err() {
                return;
            }
        }
        thread::sleep(took.saturating_mul(REST).min(LONGEST_REST));
    }
}

fn find(folder: &Path) -> Found {
    let Ok(game) = ProjectRoot::open(folder) else {
        return Found {
            scenes: Vec::new(),
            is_incomplete: true,
        };
    };
    let found = scenes::find(&game);
    let count = found.scenes.len();
    let scenes: Vec<_> = found
        .scenes
        .into_iter()
        // The engine cannot be asked for a name that is no text.
        .filter_map(|scene| PathInProject::new(&game.resolve(scene).ok()?).ok())
        .collect();
    Found {
        is_incomplete: found.incomplete || scenes.len() < count,
        scenes,
    }
}
