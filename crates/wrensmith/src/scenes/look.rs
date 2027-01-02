// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks for the scenes on the disk, again and again while somebody can see the list.
//!
//! It reads the names in the folders, and in the code of the game which scene opens first.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_channel::Receiver;
use gpui_kit::App;
use wrensmith_link::message::PathInProject;
use wrensmith_project::ProjectRoot;
use wrensmith_project::scenes::{self, Stopped};

use super::manage;
use crate::tasks::Look;

/// What one look at the disk found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Found {
    pub(super) scenes: Vec<PathInProject>,
    /// The scene that the game starts with, when that is known.
    pub(super) first: Option<PathInProject>,
    pub(super) missing: Option<Missing>,
}

/// Why a file can be missing in what a look found.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Missing {
    /// The time was over, in so many looks one after the other. The next one gets more.
    TookTooLong {
        looks: u32,
    },
    TooMuch,
    NotRead,
}

/// How long the next look may take. Each one that took too long gives the later ones twice as much, and they keep it, so
/// that a slow disk does not find everything in one look and only a part in the next.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Patience {
    pub(crate) first: Duration,
    /// How many looks took too long.
    looks: u32,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            first: Duration::from_secs(10),
            looks: 0,
        }
    }
}

impl Patience {
    /// A longer look would hold a person up who only waits for one file.
    const LONGEST: Duration = Duration::from_secs(120);

    pub(crate) fn time(self) -> Duration {
        let times = 2_u32.saturating_pow(self.looks);
        self.first.saturating_mul(times).min(Self::LONGEST)
    }

    /// Returns why something can be missing in what a look found, and remembers that it took too long.
    pub(crate) const fn judge(
        &mut self,
        stopped: Option<Stopped>,
        is_incomplete: bool,
    ) -> Option<Missing> {
        match stopped {
            Some(Stopped::TookTooLong) => {
                self.looks = self.looks.saturating_add(1);
                Some(Missing::TookTooLong { looks: self.looks })
            }
            Some(Stopped::TooMuch) => Some(Missing::TooMuch),
            None if is_incomplete => Some(Missing::NotRead),
            None => None,
        }
    }
}

/// Looks into the folder of a game now, and tells each time when something is different.
pub(super) fn begin(folder: PathBuf, mut patience: Patience, cx: &App) -> (Look, Receiver<Found>) {
    let find = move |last: Option<&Found>, goes_on: &dyn Fn() -> bool| {
        find(&folder, last, &mut patience, goes_on)
    };
    let is_cut_off = |found: &Found| !matches!(found.missing, None | Some(Missing::NotRead));
    Look::begin("scenes", find, is_cut_off, cx)
}

fn find(
    folder: &Path,
    last: Option<&Found>,
    patience: &mut Patience,
    goes_on: &dyn Fn() -> bool,
) -> Found {
    let nothing = || Found {
        scenes: Vec::new(),
        first: None,
        missing: Some(Missing::NotRead),
    };
    let Ok(game) = ProjectRoot::open(folder) else {
        return nothing();
    };
    let Some(mut found) = scenes::find_while(&game, patience.time(), goes_on) else {
        // Nobody hears this answer.
        return last.cloned().unwrap_or_else(nothing);
    };
    let count = found.scenes.len();
    let mut scenes: Vec<_> = found
        .scenes
        .drain(..)
        // The engine cannot be asked for a name that is no text.
        .filter_map(|scene| PathInProject::new(&game.resolve(scene).ok()?).ok())
        .collect();
    found.incomplete |= scenes.len() < count;
    if found.stopped.is_some()
        && let Some(last) = last
    {
        keep(&mut scenes, &last.scenes, &game);
    }
    Found {
        scenes,
        first: manage::first(&game),
        missing: patience.judge(found.stopped, found.incomplete),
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
    use std::fs;
    use std::time::Duration;

    use wrensmith_project::ProjectRoot;

    use super::{Missing, Patience, find, keep};

    #[test]
    fn a_look_that_was_cut_short_keeps_what_is_still_there() {
        let around = tempfile::tempdir().unwrap();
        let assets = around.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        for name in ["a.bsn", "b.bsn", "gone.bsn"] {
            fs::write(assets.join(name), "").unwrap();
        }
        let before = find(around.path(), None, &mut Patience::default(), &|| true);
        fs::remove_file(assets.join("gone.bsn")).unwrap();
        let game = ProjectRoot::open(around.path()).unwrap();
        let mut scenes = before.scenes.iter().skip(1).take(1).cloned().collect();
        keep(&mut scenes, &before.scenes, &game);
        assert_eq!(scenes, before.scenes[..2]);
    }

    /// Each look that took too long is told, so that a person who asked for it hears of its end.
    #[test]
    fn the_next_look_gets_more_time_and_the_later_ones_keep_it() {
        let around = tempfile::tempdir().unwrap();
        fs::create_dir_all(around.path().join("assets")).unwrap();
        fs::write(around.path().join("assets/a.bsn"), "").unwrap();
        let mut patience = Patience {
            first: Duration::ZERO,
            ..Patience::default()
        };
        let mut last = None;
        for looks in 1..3 {
            let found = find(around.path(), last.as_ref(), &mut patience, &|| true);
            assert_eq!(found.missing, Some(Missing::TookTooLong { looks }));
            last = Some(found);
        }
        patience.first = Duration::from_secs(10);
        for _ in 0..2 {
            assert_eq!(patience.time(), Duration::from_secs(40));
            let found = find(around.path(), last.as_ref(), &mut patience, &|| true);
            assert_eq!((found.missing, found.scenes.len()), (None, 1));
            last = Some(found);
        }
        patience.looks = u32::MAX;
        assert_eq!(patience.time(), Patience::LONGEST);
    }
}
