// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

use super::{Checkpoints, Kept, NeededBy};
use crate::restore::Journal;
use crate::{CheckpointId, StoreError, Work, listing};

/// Which checkpoints go away: the ones older than some days, except for the newest few.
///
/// One that somebody needs always stays, and so do those of an unfinished restore.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rule {
    /// A checkpoint stays at least this many days.
    pub days: u32,
    /// This many of the newest ones stay, however old they are.
    pub newest: usize,
}

impl Default for Rule {
    fn default() -> Self {
        Self {
            days: 30,
            newest: 10,
        }
    }
}

impl Checkpoints {
    /// Marks a checkpoint as needed, so that cleaning up leaves it.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when there is no such checkpoint or its file cannot be written.
    pub fn keep(&self, id: CheckpointId, by: NeededBy, work: &Work<'_>) -> Result<(), StoreError> {
        let _open = self.hold(work)?;
        let mut kept = Kept::open(self.folder(), id)?;
        kept.needed_by().insert(by);
        kept.save(self.folder())
    }

    /// Takes that mark away. The checkpoint goes when the rule says so.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when there is no such checkpoint or its file cannot be written.
    pub fn release(
        &self,
        id: CheckpointId,
        by: &NeededBy,
        work: &Work<'_>,
    ) -> Result<(), StoreError> {
        let _open = self.hold(work)?;
        let mut kept = Kept::open(self.folder(), id)?;
        if kept.needed_by().remove(by) {
            kept.save(self.folder())?;
        }
        Ok(())
    }

    /// Deletes one checkpoint. Ask the user first, because nothing brings it back.
    ///
    /// Its room comes free with the next [`Checkpoints::clean_up`].
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::StillNeeded`] when somebody needs it.
    pub fn delete(&self, id: CheckpointId, work: &Work<'_>) -> Result<(), StoreError> {
        let _open = self.hold(work)?;
        let is_marked = match Kept::open(self.folder(), id) {
            Ok(mut kept) => !kept.needed_by().is_empty(),
            // Nobody can use a broken one, and it keeps the others from being cleaned up.
            Err(StoreError::Damaged(_)) => false,
            Err(error) => return Err(error),
        };
        let is_needed = is_marked || Journal::needed(self.folder())?.contains(&id);
        if is_needed {
            return Err(StoreError::StillNeeded(id));
        }
        Kept::remove(self.folder(), id)
    }

    /// Deletes what the rule no longer keeps, and frees the room. It returns what went.
    ///
    /// Call it after a new checkpoint, in the background. Stopping it halfway does no harm.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when a checkpoint that stays cannot be read. Then nobody knows what it
    /// needs, and no room comes free.
    pub fn clean_up(
        &self,
        rule: Rule,
        now: SystemTime,
        work: &Work<'_>,
    ) -> Result<Vec<CheckpointId>, StoreError> {
        let mut open = self.hold(work)?;
        let unfinished = Journal::needed(self.folder())?;
        let time = Duration::from_hours(24).saturating_mul(rule.days);
        let mut removed = Vec::new();
        let mut needed = BTreeSet::new();
        for (place, id) in Kept::all(self.folder())?.into_iter().rev().enumerate() {
            work.check()?;
            let mut kept = Kept::open(self.folder(), id)?;
            let stays = place < rule.newest
                || !kept.needed_by().is_empty()
                || unfinished.contains(&id)
                // A clock that went back makes a checkpoint of the future, which is not old.
                || now
                    .duration_since(kept.clone().shown().made)
                    .map_or(true, |age| age <= time);
            if stays {
                needed.insert(kept.left_out_list);
                listing::needed(kept.list, &open.contents, &mut needed)?;
            } else {
                removed.push(id);
            }
        }
        for id in &removed {
            Kept::remove(self.folder(), *id)?;
        }
        open.contents.sweep(&needed, work)?;
        Ok(removed)
    }
}
