// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use super::InCheckpoint;
use crate::names::RepoPath;
use crate::on_disk::OnDisk;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::{Change, ChangedFile, FileKind, GoingOn, InIndex, State, commit_before};

impl Repository {
    /// Lists the files that [`Repository::leave`] changes or deletes, for the question to the person.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NothingGoesOn`] or another problem.
    pub fn what_leaving_changes(&self, watch: &Watch<'_>) -> Result<Vec<RepoPath>, GitError> {
        let state = self.plain_state(false, watch)?;
        if state.going_on.is_none() {
            return Err(Problem::NothingGoesOn.into());
        }
        Ok(self.leaving(&state).into_iter().collect())
    }

    /// Returns what stands where files change. A file that Git does not know stays where it is, and for the
    /// others something can stand in their place that Git does not know.
    fn leaving(&self, state: &State) -> BTreeSet<RepoPath> {
        let mut leaving = BTreeSet::new();
        for file in &state.files {
            if file.kind == FileKind::Repository
                || (file.change == Change::New && file.index == InIndex::Nothing)
            {
                continue;
            }
            leaving.extend(OnDisk::at(&file.path, self.top(), usize::MAX).files());
            if let Change::Moved { from } = &file.change {
                leaving.extend(OnDisk::at(from, self.top(), usize::MAX).files());
            }
        }
        leaving
    }

    /// Leaves what Git is in the middle of, and goes back to where it was before.
    ///
    /// Changes that were made since then are lost, also those in files that had nothing to do with it, so
    /// this needs a checkpoint of all changed files. Ask the person before, with the files of
    /// [`Repository::what_leaving_changes`].
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NothingGoesOn`], [`Problem::NotInCheckpoint`],
    /// [`Problem::WouldOverwrite`] or another problem.
    pub fn leave(&self, checkpoint: &impl InCheckpoint, watch: &Watch<'_>) -> Result<(), GitError> {
        let state = self.plain_state(false, watch)?;
        let leaving = self.leaving(&state);
        let going_on = state.going_on.ok_or(Problem::NothingGoesOn)?;
        let words: [&'static str; 2] = match going_on {
            GoingOn::Merge => ["merge", "--abort"],
            GoingOn::Rebase { .. } => ["rebase", "--abort"],
            GoingOn::Patches => ["am", "--abort"],
            GoingOn::CherryPick => ["cherry-pick", "--abort"],
            GoingOn::Revert => ["revert", "--abort"],
            GoingOn::Bisect => ["bisect", "reset"],
        };
        self.all_kept(&leaving, checkpoint)?;
        // All of these write over an ignored file without a word.
        let to = commit_before(self, &going_on, watch)?;
        if let Some(to) = &to {
            let from = self.last(watch)?;
            self.nothing_in_the_way(from.as_ref(), to, None, watch)?;
        }
        self.run_on_files(Order::work(&words), to.as_ref(), &watch.without_stop())?
            .well()?;
        Ok(())
    }

    /// Tells Git that these files with a conflict are solved.
    pub(crate) fn put_solved(
        &self,
        state: &State,
        solved: &[RepoPath],
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let open = |file: &&ChangedFile| matches!(file.change, Change::Conflict(_));
        let (done, open): (Vec<&ChangedFile>, Vec<&ChangedFile>) = state
            .files
            .iter()
            .filter(open)
            .partition(|file| solved.contains(&file.path));
        let mut left: Vec<RepoPath> = open.into_iter().map(|file| file.path.clone()).collect();
        left.extend(crate::commit::with_marks(done.iter().copied(), self.top()));
        if !left.is_empty() {
            return Err(Problem::Conflicts(left).into());
        }
        let entries: Vec<_> = done.into_iter().flat_map(crate::commit::whole).collect();
        self.put_into_index(&entries, None, watch)
    }
}
