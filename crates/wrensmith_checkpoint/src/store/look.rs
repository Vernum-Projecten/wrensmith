// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Looks whether the store still has what the checkpoints need.

use std::collections::BTreeSet;

use super::{Checkpoints, Kept, Open};
use crate::contents::Hash;
use crate::listing::Looks;
use crate::work::{Step, in_threads};
use crate::{CheckpointId, StoreError, Work};

/// So much is read before another session gets its turn: contents, and bytes together.
const MOST_AT_ONCE: (usize, u64) = (2_000, 64 * 1024 * 1024);

impl Checkpoints {
    /// Reads everything that the checkpoints need, and returns the ones that are not whole any more.
    ///
    /// It takes as long as reading the store, so call it when nothing else happens. Another session, or a
    /// new checkpoint, never waits long for it. Stopping it forgets nothing that it found. What is damaged gets recorded again by the next
    /// [`Checkpoints::record`], as long as the project still has it.
    ///
    /// # Errors
    ///
    /// Returns a [`StoreError`] when the store cannot be read, or when it was stopped.
    pub fn check(&self, work: &Work<'_>) -> Result<Vec<CheckpointId>, StoreError> {
        let mut waiting: Vec<(Hash, u64)> = {
            let open = self.hold(work)?;
            let (_, needed) = self.look(&open, work)?;
            let sizes = needed.into_iter();
            sizes
                .filter_map(|hash| Some((hash, open.contents.size(hash)?)))
                .collect()
        };
        let total = u64::try_from(waiting.len()).ok();
        let mut done = 0_u64;
        while !waiting.is_empty() {
            let (most, mut room) = MOST_AT_ONCE;
            let mut now = Vec::new();
            while now.len() < most
                && room > 0
                && let Some((hash, size)) = waiting.pop()
            {
                room = room.saturating_sub(size);
                now.push(hash);
            }
            let mut open = self.hold(work)?;
            let mut wrong = BTreeSet::new();
            let read = |hash| (hash, open.contents.is_whole(hash, work));
            let looked = in_threads(now.into_iter(), work, read, |(hash, is_whole)| {
                done = done.saturating_add(1);
                work.tell(Step::Checking, done, total);
                if !is_whole? {
                    wrong.insert(hash);
                }
                Ok::<(), StoreError>(())
            });
            for hash in wrong {
                open.contents.distrust(hash);
            }
            open.contents.note()?;
            looked?;
            work.check()?;
        }
        let mut open = self.hold(work)?;
        // Another session can have cleaned up or repaired something since then.
        let (_, needed) = self.look(&open, work)?;
        open.contents.look_again(&needed, work)?;
        Ok(self.look(&open, work)?.0)
    }

    /// Returns the checkpoints of which something is gone, too short or known to be wrong, and every
    /// content that they need. It reads only their lists.
    pub(super) fn look(
        &self,
        open: &Open,
        work: &Work<'_>,
    ) -> Result<(Vec<CheckpointId>, BTreeSet<Hash>), StoreError> {
        let mut looks = Looks::default();
        let mut damaged = Vec::new();
        for id in Kept::all(&self.store)? {
            let is_whole = match Kept::open(&self.store, id) {
                Ok(kept) => {
                    looks.needed.insert(kept.left_out_list);
                    looks.is_whole(kept.list, &open.contents, work)?
                        && open.contents.size(kept.left_out_list).is_some()
                }
                Err(_) => false,
            };
            if !is_whole {
                damaged.push(id);
            }
        }
        Ok((damaged, looks.needed))
    }
}
