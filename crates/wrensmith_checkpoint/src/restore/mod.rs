// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Brings an earlier state back.
//!
//! The present state is recorded first. Then every earlier file is written to a folder of ours in the
//! project, on the disk where it has to be. Only when all of them are there and checked, a note says
//! that the project changes, and from then on files only get another name. So a full disk or a damaged
//! checkpoint shows before anything changes. After a crash the note says how to go on or back.
//!
//! - `plan`: what has to happen
//! - `stage`: gets the files ready
//! - `change`: changes the project
//! - `journal`: the note

mod change;
mod journal;
mod plan;
mod stage;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use wrensmith_project::{Foreign, flush_folder};

pub(crate) use journal::Journal;
pub use plan::WhyKept;

use plan::Plan;
use stage::{Stage, cannot};

use crate::scan::RESTORING;
use crate::store::{Kept, Open};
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
        let mut open = self.hold(work)?;
        if self.stopped()?.is_some() {
            return Err(RestoreError::Unfinished);
        }
        self.restore_in(&mut open, to, None, now, work)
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
        let mut open = self.hold(work)?;
        let Some(journal) = self.stopped()? else {
            return Ok(None);
        };
        let to = match way {
            Way::On => journal.to,
            Way::Back => journal.before,
        };
        self.restore_in(&mut open, to, Some(journal), now, work)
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
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Restored, RestoreError> {
        let root = self.root().folder();
        let wanted = self.state(open, &Kept::open(self.folder(), to)?)?;
        let also: BTreeSet<&Path> = wanted.entries.keys().map(PathBuf::as_path).collect();
        let new = NewCheckpoint {
            now,
            cause: Cause::Restore(to),
            label: None,
            needed_by: None,
        };
        let (kept, present) = self.record_in(open, new, &also, work)?;
        let present_id = kept.shown().id;
        let mut plan = Plan::new(&present, &wanted);
        // Both ways of an earlier restore stay as they are, however often it stops.
        let mut journal = earlier.unwrap_or_else(|| Journal::new(present_id, to));
        let before = journal.before;
        if plan.is_empty() {
            journal.close(self.folder(), root)?;
            return Ok(restored(before, &plan, &[]));
        }
        let held = change::in_use(root, &plan);
        if !held.is_empty() {
            return Err(RestoreError::InUse(
                held.into_iter().map(Foreign::from).collect(),
            ));
        }
        let folder = tempfile::Builder::new()
            .prefix(RESTORING)
            .tempdir_in(root)
            .map_err(cannot)?;
        let name = folder.path().file_name().unwrap_or_default();
        journal.add_folder(name.to_string_lossy().into_owned());
        journal.save(self.folder())?;
        let mut stage = Stage::new(folder.path().to_owned());
        let filled = stage
            .fill(root, &mut plan, &open.contents, now, work)
            .and_then(|()| Ok(work.check()?));
        if let Err(error) = filled {
            drop(folder);
            if !journal.changes {
                journal.close(self.folder(), root)?;
            }
            return Err(error);
        }
        flush_folder(folder.path());
        flush_folder(root);
        journal.changes = true;
        journal.save(self.folder())?;
        let changed = change::change(root, &plan, &stage, work);
        // From here on the folder belongs to the note.
        let _ours: PathBuf = folder.keep();
        let kept = changed.map_err(|halt| RestoreError::Halted {
            before,
            path: halt.path.into(),
            source: halt.source,
        })?;
        journal.close(self.folder(), root)?;
        Ok(restored(before, &plan, &kept))
    }
}

/// Puts together what happened, without what stayed.
fn restored(before: CheckpointId, plan: &Plan, kept: &[(PathBuf, WhyKept)]) -> Restored {
    let stayed: BTreeSet<&PathBuf> = kept.iter().map(|(path, _)| path).collect();
    let written = plan.put.keys().filter(|path| !stayed.contains(path));
    let removed = plan.remove.keys();
    let removed = removed.filter(|path| !stayed.contains(path) && !plan.put.contains_key(*path));
    let mut all: Vec<(Foreign<PathBuf>, WhyKept)> = Vec::new();
    let known = plan.kept.iter().chain(kept);
    all.extend(known.map(|(path, why)| (path.clone().into(), *why)));
    all.sort_by(|(one, _), (other, _)| one.raw().cmp(other.raw()));
    Restored {
        before,
        written: written.map(|path| path.clone().into()).collect(),
        removed: removed.map(|path| path.clone().into()).collect(),
        kept: all,
    }
}
