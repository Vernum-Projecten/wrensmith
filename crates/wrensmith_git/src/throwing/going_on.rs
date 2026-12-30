// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs;

use wrensmith_process::Word;

use super::InCheckpoint;
use super::leave::only_in_index;
use super::picking::picking;
use crate::names::RepoPath;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Done, Order, Watch};
use crate::state::{
    Began, Change, ChangedFile, GoingOn, OpenStep, State, Step, began, rebase_list_with,
    still_to_come,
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

/// What the person says about a step of Git.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StepIs {
    /// The history has it, also when only a part of it was wanted or nothing.
    Done,
    /// It is missing, and Git makes it now.
    Missing,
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

/// A shell gets this with the list of Git behind it, and puts ours in its place.
///
/// <https://git-scm.com/docs/git#Documentation/git.txt-GITSEQUENCEEDITOR>
const PUT_OUR_LIST: &str = "cp \"$WRENSMITH_GIT_LIST\"";

impl Repository {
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
    /// ([`Repository::skip`] passes over it), [`Problem::IsItDone`] with a question for the person,
    /// [`Problem::HasChanges`] when changed files stand in the way, or another problem. For [`GoingOn::Bisect`] it returns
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
        let stands_in_files = state.files.iter().any(|file| file.change != Change::New);
        let open = match state.going_on {
            Some(GoingOn::MoreToCome { .. }) => began(self, watch)?,
            // With changed files the person is in the middle of the step.
            Some(GoingOn::Rebase { .. }) if !stands_in_files => began(self, watch)?,
            _ => Began::Done,
        };
        let open = match open {
            Began::Done => None,
            Began::Open(step) => Some(step),
            Began::Unsure(_, about) => return Err(Problem::IsItDone(about).into()),
        };
        self.put_solved(&state, solved, marks_can_stay, watch)?;
        self.go_on_with(&state, what, open.as_ref(), watch)
    }

    /// Goes on after the person said whether the step of [`Problem::IsItDone`] is done.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::ChangedMeanwhile`] when the question is another one by now, and the problems of
    /// [`Repository::go_on`].
    pub fn go_on_after(
        &self,
        step: &OpenStep,
        answer: StepIs,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        let state = self.plain_state(false, watch)?;
        let going_on = state.going_on.clone().ok_or(Problem::NothingGoesOn)?;
        let what = command_of(&going_on).ok_or(Problem::GoingOn(going_on))?;
        let Began::Unsure(line, now) = began(self, watch)? else {
            return Err(Problem::ChangedMeanwhile(Vec::new()).into());
        };
        if now != *step {
            return Err(Problem::ChangedMeanwhile(Vec::new()).into());
        }
        let again = (answer == StepIs::Missing).then_some(&line);
        self.go_on_with(&state, what, again, watch)
    }

    fn go_on_with(
        &self,
        state: &State,
        what: &'static str,
        again: Option<&Step>,
        watch: &Watch<'_>,
    ) -> Result<WentOn, GitError> {
        self.person(watch)?;
        if let Some(step) = again {
            let mut coming = still_to_come(self);
            coming.extend(step.commit.clone());
            self.nothing_in_the_way_of(&coming, watch)?;
            if let Some(stopped) = self.make_again(state, step, watch)? {
                return Ok(stopped);
            }
        }
        self.move_on(&[what, "--continue"], watch)
    }

    /// Makes a step that Git began and did not end, because Git itself passes over it.
    ///
    /// Something comes back when a conflict stops it.
    fn make_again(
        &self,
        state: &State,
        step: &Step,
        watch: &Watch<'_>,
    ) -> Result<Option<WentOn>, GitError> {
        let without_stop = watch.without_stop();
        if matches!(state.going_on, Some(GoingOn::Rebase { .. })) {
            let folder = self.runner().own_folder()?;
            let list = folder.path().join("list");
            fs::write(&list, rebase_list_with(self, step))?;
            let order = Order::work(&["rebase", "--edit-todo"])
                .with("GIT_SEQUENCE_EDITOR", Word::fixed(PUT_OUR_LIST))
                .with("WRENSMITH_GIT_LIST", Word::path(&list)?);
            self.ask(order, &without_stop)?;
            return Ok(None);
        }
        let order = picking(self, step, watch)?;
        let order = order.ok_or_else(|| state.going_on.clone().map(Problem::GoingOn));
        let order = order.map_err(|going_on| going_on.unwrap_or(Problem::NothingGoesOn))?;
        let done = self.run_on_files(order, None, &without_stop)?;
        if done.ended.went_well() {
            Ok(None)
        } else {
            self.why_it_stopped(done, watch).map(Some)
        }
    }

    /// Passes over the present commit of a rebase, or of several that are copied or undone, and goes on.
    ///
    /// Its changes go, also those of the person since then, so this needs a checkpoint of the files that
    /// [`Repository::what_skipping_changes`] names. `index_can_go` says that a version may go that only the
    /// index has.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NotInCheckpoint`], [`Problem::IndexHasMore`] and the problems of
    /// [`Repository::go_on`]. A merge has nothing to pass over, and is [`Problem::GoingOn`].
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
        only_in_index(&state, index_can_go)?;
        self.all_kept(&self.changed_on_disk(&state), checkpoint)?;
        self.let_the_index_go(&state, watch)?;
        self.move_on(&[what, "--skip"], watch)
    }

    fn move_on(&self, words: &[&'static str], watch: &Watch<'_>) -> Result<WentOn, GitError> {
        self.nothing_in_the_way_of(&still_to_come(self), watch)?;
        let done = self.run_on_files(Order::work(words), None, &watch.without_stop())?;
        if done.ended.went_well() {
            return Ok(WentOn::ToTheEnd);
        }
        self.why_it_stopped(done, watch)
    }

    fn why_it_stopped(&self, done: Done, watch: &Watch<'_>) -> Result<WentOn, GitError> {
        // `git commit` inside of it says things in its output, and the letters differ from place to place.
        let output = String::from_utf8_lossy(&done.output);
        let said = format!("{}\n{output}", done.words.raw()).to_lowercase();
        let has = |texts: &[&str]| texts.iter().any(|text| said.contains(text));
        // The last one is that of `git am`, and of a rebase that uses it.
        let is_empty = [
            "is now empty",
            "nothing to commit",
            "nothing added to commit",
            "no changes - did you",
        ];
        if has(&is_empty) {
            return Err(GitError::with_words(Problem::NothingToCommit, done.words));
        }
        let state = self.plain_state(false, watch)?;
        let is_open = |file: &ChangedFile| matches!(file.change, Change::Conflict(_));
        // A rebase says the last ones also when Git was ended while it wrote files.
        let in_the_way = [
            "you have unstaged changes",
            "your local changes",
            "you have staged changes",
            "you have uncommitted changes",
            "could not commit staged changes",
            "you must edit all merge conflicts",
        ];
        if has(&in_the_way) && !state.files.iter().any(is_open) {
            let changed = state.files.into_iter();
            let changed = changed.filter(|file| file.change != Change::New);
            let changed = changed.map(|file| file.path).collect();
            let problem = Problem::HasChanges(changed);
            return Err(GitError::with_words(problem, done.words));
        }
        let last = self.last(watch)?.ok_or(Problem::NoCommit)?;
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
        let solved: BTreeSet<&RepoPath> = solved.iter().collect();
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
        let entries: Vec<_> = done.into_iter().flat_map(crate::commit::whole).collect();
        if !marks_can_stay {
            self.no_marks_with(&entries, watch)?;
        }
        self.put_into_index(&entries, None, watch)
    }
}
