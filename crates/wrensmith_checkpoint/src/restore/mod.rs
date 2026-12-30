// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Brings an earlier state back.
//!
//! The present state is recorded first. Then every earlier file is written to a folder of ours in the
//! project, on the disk where it has to be. Only when all of them are there and checked, a note says
//! that the project changes, and from then on files only get another name. So a full disk, a damaged
//! checkpoint or a folder without rights shows before anything changes. A file that goes moves to our
//! folder first and is compared there. After a crash the note says how to go on or back.
//!
//! - `plan`: what has to happen
//! - `stage`: gets the files ready
//! - `change`: changes the project
//! - `journal`: the note

mod change;
mod journal;
mod plan;
mod stage;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::Foreign;

pub(crate) use journal::Journal;
pub use plan::WhyKept;

use change::{Change, Clock};
use journal::Found;
use plan::{Old, Plan};
use stage::Stage;

use crate::contents::Hash;
use crate::listing::Entry;
use crate::store::{Kept, Open, State};
use crate::work::{Step, in_threads};
use crate::{Cause, CheckpointId, Checkpoints, NewCheckpoint, RestoreError, StoreError, Work};

/// What a restore did.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Restored {
    /// The checkpoint with the state before it. Restoring that one undoes this.
    pub before: CheckpointId,
    /// Files and links that came back, or are as they were.
    pub written: Vec<Foreign<PathBuf>>,
    /// Files and links that are gone, because the checkpoint had none there. `before` has them.
    pub removed: Vec<Foreign<PathBuf>>,
    /// What stayed as it is now, and why. The project is not quite as it was there.
    pub kept: Vec<(Foreign<PathBuf>, WhyKept)>,
}

/// A restore that stopped in the middle, for example when the computer went out.
///
/// A part of the project is from now and a part from then. Ask the user which way to go.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct Unfinished {
    /// The state before the restore, for [`Way::Back`].
    pub before: CheckpointId,
    /// The state that the user asked for, for [`Way::On`].
    pub to: CheckpointId,
}

/// Which way to finish a restore that stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Way {
    /// To the state that the user asked for.
    On,
    /// To the state before the restore.
    Back,
}

impl Checkpoints {
    /// Brings the project back to a checkpoint, after recording its present state.
    ///
    /// Files that are not recorded stay: ignored ones, secrets, and whatever changes while this runs.
    /// Git stays as it is too, so it shows the files that came back as changes.
    ///
    /// Only the user may ask for this.
    ///
    /// # Errors
    ///
    /// Returns a [`RestoreError`]. With each of them but [`RestoreError::Halted`], the project is as it
    /// was.
    pub fn restore(
        &self,
        to: CheckpointId,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Restored, RestoreError> {
        // Waiting for another session takes time too.
        let clock = Clock::starting(now);
        let mut open = self.hold(work)?;
        if self.stopped()?.is_some() {
            return Err(RestoreError::Unfinished);
        }
        self.restore_in(&mut open, to, None, clock, work)
    }

    /// Looks for a restore that stopped in the middle. Ask when a project opens, before anything reads
    /// it.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the note about it cannot be read.
    pub fn unfinished(&self, work: &Work<'_>) -> Result<Option<Unfinished>, StoreError> {
        // Without the lock, a restore that another session makes right now would look like one.
        let _open = self.hold(work)?;
        Ok(self.stopped()?.map(|journal| Unfinished {
            before: journal.before,
            to: journal.to,
        }))
    }

    /// Finishes a restore that stopped, in the way that the user chose.
    ///
    /// The mixed state is recorded first, so nothing gets lost that somebody wrote since then. Without
    /// an unfinished restore nothing happens, and nothing comes back.
    ///
    /// # Errors
    ///
    /// Returns a [`RestoreError`]. The restore stays unfinished then.
    pub fn finish(
        &self,
        way: Way,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Option<Restored>, RestoreError> {
        let clock = Clock::starting(now);
        let mut open = self.hold(work)?;
        let Some(journal) = self.stopped()? else {
            return Ok(None);
        };
        let to = match way {
            Way::On => journal.to,
            Way::Back => journal.before,
        };
        self.restore_in(&mut open, to, Some(journal), clock, work)
            .map(Some)
    }

    /// Returns the note of a restore that changed something. One that did not is cleaned up here.
    fn stopped(&self) -> Result<Option<Journal>, StoreError> {
        let Some(mut journal) = Journal::open(self.folder())? else {
            return Ok(None);
        };
        if journal.changes {
            return Ok(Some(journal));
        }
        journal.close(self.folder(), self.root().folder())?;
        Ok(None)
    }

    fn restore_in(
        &self,
        open: &mut Open,
        to: CheckpointId,
        earlier: Option<Journal>,
        clock: Clock,
        work: &Work<'_>,
    ) -> Result<Restored, RestoreError> {
        let root = self.root().folder();
        if let Some(journal) = &earlier {
            self.give_back(open, journal, clock, work)?;
        }
        let wanted = self.state(open, &Kept::open(self.folder(), to)?)?;
        let mut also: BTreeSet<PathBuf> = wanted.entries.keys().cloned().collect();
        also.extend(earlier.iter().flat_map(Journal::places));
        let (present_id, mut plan) = self.record_whole(open, &wanted, &also, clock, work)?;
        // Both ways of an earlier restore stay as they are, however often it stops.
        let mut journal = earlier.unwrap_or_else(|| Journal::new(present_id, to));
        let before = journal.before;
        if plan.is_empty() {
            journal.close(self.folder(), root)?;
            return Ok(restored(before, &plan, &BTreeMap::new()));
        }
        let held = change::in_use(root, &plan);
        if !held.is_empty() {
            return Err(RestoreError::InUse(
                held.into_iter().map(Foreign::from).collect(),
            ));
        }
        let mut stage = Stage::new(root, &plan)?;
        journal.begin(&stage.folders(), &stage.places());
        journal.save(self.folder())?;
        let filled = stage.fill(&mut plan, &open.contents, work);
        if let Err(error) = filled.and_then(|()| Ok(work.check()?)) {
            drop(stage);
            if !journal.changes {
                journal.close(self.folder(), root)?;
            }
            return Err(error);
        }
        journal.changes = true;
        journal.save(self.folder())?;
        // From here on the folders belong to the note.
        stage.keep();
        let changed = Change::new(root, &plan, &stage, clock).run(work);
        let kept = changed.map_err(|halt| RestoreError::Halted {
            before,
            path: halt.path.into(),
            source: halt.source,
        })?;
        journal.close(self.folder(), root)?;
        Ok(restored(before, &plan, &kept))
    }

    /// Records the present state, and makes sure that the store really has everything that goes.
    ///
    /// The store can be damaged, and the system can say that a file did not change although it did. Then
    /// the project has the only good copy, and it is recorded again.
    fn record_whole(
        &self,
        open: &mut Open,
        wanted: &State,
        also: &BTreeSet<PathBuf>,
        clock: Clock,
        work: &Work<'_>,
    ) -> Result<(CheckpointId, Plan), RestoreError> {
        let mut doubtful = BTreeSet::new();
        let also: BTreeSet<&Path> = also.iter().map(PathBuf::as_path).collect();
        let mut tries = 0;
        loop {
            let new = NewCheckpoint {
                now: clock.now(),
                cause: Cause::Restore(wanted.id),
                label: None,
                needed_by: None,
            };
            let (kept, present) = self.record_in(open, new, &also, &doubtful, work)?;
            let id = kept.shown().id;
            let plan = Plan::new(self.root().folder(), &present, wanted);
            let doubts = self.doubts(open, &plan, work)?;
            tries += 1;
            if doubts.broken.is_empty() && (doubts.changed.is_empty() || tries == TRIES) {
                // One that changes all the time stays, because it is compared again when it goes.
                return Ok((id, plan));
            }
            Kept::remove(self.folder(), id)?;
            if tries == TRIES {
                let place = doubts.broken.first().map(|hash| open.contents.place(*hash));
                return Err(StoreError::Damaged(place.unwrap_or_default()).into());
            }
            for hash in doubts.broken {
                open.contents.distrust(hash);
            }
            doubtful.extend(doubts.changed);
        }
    }

    /// Compares everything that goes with what the store has of it.
    fn doubts(&self, open: &Open, plan: &Plan, work: &Work<'_>) -> Result<Doubts, StoreError> {
        let mut doubts = Doubts::default();
        let root = self.root().folder();
        let files = plan.goes().filter_map(|(path, old)| match old.entry {
            Entry::File { hash, .. } => Some((path, old, hash)),
            Entry::Link { .. } | Entry::Folder { .. } => None,
        });
        let files: Vec<(&PathBuf, &Old, Hash)> = files.collect();
        let total = u64::try_from(files.len()).ok();
        let mut done = 0_u64;
        let compare = |(path, old, hash): (&PathBuf, &Old, Hash)| {
            // A file that is gone or closed by now is looked at again when it goes.
            let is_same = change::is_recorded(&root.join(path), &old.entry).unwrap_or(true);
            let is_whole = open.contents.is_whole(hash, work);
            (path.clone(), hash, is_same, is_whole)
        };
        in_threads(
            files.into_iter(),
            work,
            compare,
            |(path, hash, is_same, is_whole)| {
                done = done.saturating_add(1);
                work.tell(Step::Checking, done, total);
                if !is_whole? {
                    doubts.broken.insert(hash);
                }
                if !is_same {
                    doubts.changed.insert(path);
                }
                Ok::<(), StoreError>(())
            },
        )?;
        work.check()?;
        Ok(doubts)
    }

    /// Gives files of the user their place back that a crash left in one of our folders.
    ///
    /// That happens when somebody wrote to a file in the moment in which it went. What stands in its
    /// place is recorded before.
    fn give_back(
        &self,
        open: &mut Open,
        journal: &Journal,
        clock: Clock,
        work: &Work<'_>,
    ) -> Result<(), RestoreError> {
        let root = self.root().folder();
        let left = journal.left_behind(root);
        if left.is_empty() {
            journal.remove_folders(root);
            return Ok(());
        }
        // One that cannot be read makes us keep more, and never less.
        let states = [journal.before, journal.to].map(|id| {
            let kept = Kept::open(self.folder(), id);
            kept.and_then(|kept| self.state(open, &kept)).ok()
        });
        let is_recorded = |found: &Found| {
            states.iter().flatten().any(|state| {
                state.entries.get(&found.path).is_some_and(|entry| {
                    let is_whole = match entry {
                        Entry::File { hash, .. } => {
                            open.contents.is_whole(*hash, work).unwrap_or(false)
                        }
                        Entry::Link { .. } | Entry::Folder { .. } => true,
                    };
                    is_whole && change::is_recorded(&found.at, entry).unwrap_or(false)
                })
            })
        };
        let ours: Vec<Found> = left
            .into_iter()
            .filter(|found| !is_recorded(found))
            .collect();
        work.check()?;
        if !ours.is_empty() {
            let new = NewCheckpoint {
                now: clock.now(),
                cause: Cause::Restore(journal.to),
                label: None,
                needed_by: None,
            };
            let places = journal.places();
            let also = places.iter().map(PathBuf::as_path).collect();
            self.record_in(open, new, &also, &BTreeSet::new(), work)?;
        }
        for found in ours {
            change::give_back(root, &found).map_err(|source| RestoreError::Halted {
                before: journal.before,
                path: found.path.clone().into(),
                source,
            })?;
        }
        journal.remove_folders(root);
        Ok(())
    }
}

/// So often the present state is recorded when the store or the system said something wrong.
const TRIES: u32 = 3;

/// What does not fit when the project is compared with the checkpoint that was just made.
#[derive(Debug, Default)]
struct Doubts {
    /// Contents that are damaged in the store.
    broken: BTreeSet<Hash>,
    /// Files that hold something else than the checkpoint says.
    changed: BTreeSet<PathBuf>,
}

/// Puts together what happened, without what stayed.
fn restored(before: CheckpointId, plan: &Plan, stayed: &BTreeMap<PathBuf, WhyKept>) -> Restored {
    let written = plan.put.keys().filter(|path| !stayed.contains_key(*path));
    let removed = plan.remove.keys();
    let removed =
        removed.filter(|path| !stayed.contains_key(*path) && !plan.put.contains_key(*path));
    let known = plan.kept.iter().map(|(path, why)| (path, *why));
    let known = known.chain(stayed.iter().map(|(path, why)| (path, *why)));
    let mut all: Vec<(Foreign<PathBuf>, WhyKept)> = known
        .map(|(path, why)| (path.clone().into(), why))
        .collect();
    all.sort_by(|(one, _), (other, _)| one.raw().cmp(other.raw()));
    Restored {
        before,
        written: written.map(|path| path.clone().into()).collect(),
        removed: removed.map(|path| path.clone().into()).collect(),
        kept: all,
    }
}
