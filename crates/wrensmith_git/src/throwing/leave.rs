// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use super::InCheckpoint;
use crate::commit::with_marks;
use crate::names::RepoPath;
use crate::on_disk::OnDisk;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::{
    Change, ChangedFile, FileKind, GoingOn, InIndex, State, commit_before, still_to_come,
};

/// How far Git came.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum WentOn {
    /// Everything is done.
    ToTheEnd,
    /// The next commit has a conflict in these files.
    Conflicts(Vec<RepoPath>),
}

/// Returns the command of Git that goes on.
const fn command_of(going_on: &GoingOn) -> Option<&'static str> {
    match going_on {
        GoingOn::Merge => Some("merge"),
        GoingOn::Rebase { .. } => Some("rebase"),
        GoingOn::Patches => Some("am"),
        GoingOn::CherryPick | GoingOn::MoreToCome { undoes: false, .. } => Some("cherry-pick"),
        GoingOn::Revert | GoingOn::MoreToCome { undoes: true, .. } => Some("revert"),
        GoingOn::Bisect => None,
    }
}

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
        Ok(match state.going_on {
            Some(GoingOn::MoreToCome { .. }) => Vec::new(),
            _ => self.leaving(&state).into_iter().collect(),
        })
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
    /// [`Repository::what_leaving_changes`]. `index_can_go` says that a version may go that only the index
    /// has. With [`GoingOn::MoreToCome`] nothing goes, and the commits that are done stay.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NothingGoesOn`], [`Problem::NotInCheckpoint`], [`Problem::IndexHasMore`],
    /// [`Problem::WouldOverwrite`] or another problem.
    pub fn leave(
        &self,
        index_can_go: bool,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let state = self.plain_state(false, watch)?;
        let leaving = self.leaving(&state);
        let going_on = state.going_on.clone().ok_or(Problem::NothingGoesOn)?;
        let words: [&'static str; 2] = match going_on {
            GoingOn::Merge => ["merge", "--abort"],
            GoingOn::Rebase { .. } => ["rebase", "--abort"],
            GoingOn::Patches => ["am", "--abort"],
            GoingOn::CherryPick => ["cherry-pick", "--abort"],
            GoingOn::Revert => ["revert", "--abort"],
            GoingOn::Bisect => ["bisect", "reset"],
            // Everything up to here is in commits, and they stay.
            GoingOn::MoreToCome { undoes: false, .. } => ["cherry-pick", "--quit"],
            GoingOn::MoreToCome { undoes: true, .. } => ["revert", "--quit"],
        };
        if matches!(going_on, GoingOn::MoreToCome { .. }) {
            self.ask(Order::work(&words), &watch.without_stop())?;
            return Ok(());
        }
        self.all_kept(&leaving, checkpoint)?;
        let _unfinished = self.runner().begin()?;
        self.let_the_index_go(&state, index_can_go, watch)?;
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

    /// Git leaves nothing when a file has one version in the index and another one on the disk.
    fn let_the_index_go(
        &self,
        state: &State,
        can_go: bool,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let more = state
            .files
            .iter()
            .filter(|file| file.index == InIndex::Another);
        let more: Vec<&ChangedFile> = more.collect();
        if !can_go && !more.is_empty() {
            let paths = more.iter().map(|file| file.path.clone()).collect();
            return Err(Problem::IndexHasMore(paths).into());
        }
        let entries: Vec<_> = more.into_iter().flat_map(crate::commit::whole).collect();
        self.put_into_index(&entries, None, watch)
    }

    /// Goes on with what Git is in the middle of, after the person chose in every file with a conflict.
    ///
    /// `solved` are those files. A merge ends with its commit, and the message of Git. Use
    /// [`Repository::commit`] for another one.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Conflicts`] when a file is not solved, [`Problem::HasMarks`] when one still has the
    /// marks of a conflict and `marks_can_stay` does not allow it, [`Problem::NothingGoesOn`],
    /// [`Problem::WouldOverwrite`], [`Problem::NothingToCommit`] when a copied commit has nothing left
    /// ([`Repository::skip`] passes over it), or another problem. For [`GoingOn::Bisect`] it returns
    /// [`Problem::GoingOn`], because only `git bisect good` and `git bisect bad` in a terminal go on.
    pub fn go_on(
        &self,
        solved: &[RepoPath],
        marks_can_stay: bool,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        let state = self.plain_state(false, watch)?;
        let going_on = state.going_on.clone().ok_or(Problem::NothingGoesOn)?;
        let what = command_of(&going_on).ok_or(Problem::GoingOn(going_on))?;
        self.put_solved(&state, solved, marks_can_stay, watch)?;
        self.person(watch)?;
        self.move_on(&[what, "--continue"], watch)
    }

    /// Passes over the present commit of a rebase, or of several that are copied or undone, and goes on.
    ///
    /// Its changes go, also those of the person since then, so this needs a checkpoint as
    /// [`Repository::leave`] does.
    ///
    /// # Errors
    ///
    /// Returns the problems of [`Repository::leave`] and [`Repository::go_on`]. A merge has nothing to
    /// pass over, and is [`Problem::GoingOn`].
    pub fn skip(
        &self,
        index_can_go: bool,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        let state = self.plain_state(false, watch)?;
        let going_on = state.going_on.clone().ok_or(Problem::NothingGoesOn)?;
        let can_skip = !matches!(going_on, GoingOn::Merge | GoingOn::MoreToCome { .. });
        let what = command_of(&going_on).filter(|_| can_skip);
        let what = what.ok_or(Problem::GoingOn(going_on))?;
        self.all_kept(&self.leaving(&state), checkpoint)?;
        self.let_the_index_go(&state, index_can_go, watch)?;
        self.move_on(&[what, "--skip"], watch)
    }

    fn move_on(&self, words: &[&'static str], watch: &Watch<'_>) -> Result<WentOn, GitError> {
        self.nothing_in_the_way_of(&still_to_come(self), watch)?;
        let last = self.last(watch)?.ok_or(Problem::NoCommit)?;
        let done = self.run_on_files(Order::work(words), None, &watch.without_stop())?;
        if done.ended.went_well() {
            return Ok(WentOn::ToTheEnd);
        }
        if done.words.raw().contains("is now empty") {
            return Err(GitError::with_words(Problem::NothingToCommit, done.words));
        }
        self.after_joining(done, last, watch).map(WentOn::Conflicts)
    }

    /// Tells Git that these files with a conflict are solved.
    pub(crate) fn put_solved(
        &self,
        state: &State,
        solved: &[RepoPath],
        marks_can_stay: bool,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let open = |file: &&ChangedFile| matches!(file.change, Change::Conflict(_));
        let (done, open): (Vec<&ChangedFile>, Vec<&ChangedFile>) = state
            .files
            .iter()
            .filter(open)
            .partition(|file| solved.contains(&file.path));
        let left: Vec<RepoPath> = open.into_iter().map(|file| file.path.clone()).collect();
        if !left.is_empty() {
            return Err(Problem::Conflicts(left).into());
        }
        if !marks_can_stay {
            // Somebody can have put a file into the index with the marks still in it.
            let in_index = state.files.iter();
            let in_index = in_index.filter(|file| file.index != InIndex::Nothing);
            let marked = with_marks(done.iter().copied().chain(in_index), self.top());
            if !marked.is_empty() {
                return Err(Problem::HasMarks(marked).into());
            }
        }
        let entries: Vec<_> = done.into_iter().flat_map(crate::commit::whole).collect();
        self.put_into_index(&entries, None, watch)
    }
}
