// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! What is changed in a repository, and what goes on there.
//!
//! - `file`: one changed file
//! - `reader`: the answer of `git status`
//! - `moved`: files that got another place, which `git status` shows as gone and new
//! - `going_on`: a merge, a rebase and the like
//! - `handed`: solved steps that the app gave to Git to end
//! - `plan`: the lists of commits that Git goes through
//! - `waits`: whether the changes in the index are those of the present step
//! - `lists`: what a rebase lost between them, and what has to be there at its end

mod began;
mod file;
mod going_on;
mod handed;
mod joined;
mod lists;
mod moved;
mod plan;
pub(crate) mod reader;
mod waits;

use std::time::SystemTime;

use wrensmith_project::Foreign;

pub(crate) use began::{
    GoesOn, after_an_empty_message, began, is_beside, keeps_its_message, step_waits,
    waits_in_the_index,
};
pub use file::{Change, ChangedFile, Conflict, FileKind, InIndex};
pub use going_on::GoingOn;
pub(crate) use going_on::{Before, before as commit_before, look as what_goes_on};
pub(crate) use handed::{Handed, hand_over, not_made};
pub(crate) use joined::joined_message;
pub(crate) use lists::Expected;
pub use lists::LostSteps;
pub(crate) use plan::{Began, Step, is_first_pick, present, rebase_list_with, still_to_come};
pub use plan::{OpenStep, StepDoes};

use crate::names::{BranchName, CommitId, RepoPath};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::throwing::LeftBehind;

/// The state of a repository at one moment.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct State {
    /// What is open.
    pub head: Head,
    /// The branch on a server that the open branch belongs to.
    pub upstream: Option<Upstream>,
    /// What Git is in the middle of.
    pub going_on: Option<GoingOn>,
    /// The files that differ from the last commit, in the order of their paths.
    pub files: Vec<ChangedFile>,
    /// Repositories in this one that are no submodules. Git would take them as one thing without their
    /// files, so the app leaves them out.
    pub repositories: Vec<RepoPath>,
    /// Files and whole folders that Git ignores. It is empty unless [`Repository::state_with_ignored`]
    /// asked for them.
    pub ignored: Vec<RepoPath>,
    /// Files that the app was throwing away when it was ended. Tell the person with the name of the folder,
    /// and offer [`Repository::put_back`] with
    /// [`LeftState::CanComeBack`](crate::LeftState::CanComeBack).
    pub left_behind: Vec<LeftBehind>,
    /// When this computer last got something from a server. The counts in
    /// [`State::upstream`] are from then.
    pub fetched: Option<SystemTime>,
}

/// What is open in a repository.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Head {
    /// A branch.
    Branch {
        /// Its name.
        name: BranchName,
        /// Its last commit. A new repository has none.
        last: Option<CommitId>,
    },
    /// A commit without a branch. New commits here belong to no branch.
    Commit(CommitId),
}

impl Head {
    /// Returns the last commit.
    #[must_use]
    pub const fn last(&self) -> Option<&CommitId> {
        match self {
            Self::Branch { last, .. } => last.as_ref(),
            Self::Commit(commit) => Some(commit),
        }
    }

    /// Returns the open branch.
    #[must_use]
    pub const fn branch(&self) -> Option<&BranchName> {
        match self {
            Self::Branch { name, .. } => Some(name),
            Self::Commit(_) => None,
        }
    }
}

/// The branch on a server that a branch belongs to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Upstream {
    /// Its name, such as `origin/main`.
    pub name: Foreign<String>,
    /// How far the two are apart, or nothing when the branch is gone from the server.
    pub apart: Option<Apart>,
}

/// How far two branches are apart.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Apart {
    /// Commits that only the branch here has.
    pub ahead: u64,
    /// Commits that only the other one has.
    pub behind: u64,
}

impl Repository {
    /// Looks at the state. It changes nothing, also not the index. Only a commit that Git was copying when the app
    /// was ended in the middle of its own commit gets its name back.
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when there is no answer.
    pub fn state(&self, watch: &Watch<'_>) -> Result<State, GitError> {
        let mut state = self.plain_state(false, watch)?;
        moved::find(self, &mut state, watch)?;
        Ok(state)
    }

    /// Looks at the state with what Git ignores.
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when there is no answer.
    pub fn state_with_ignored(&self, watch: &Watch<'_>) -> Result<State, GitError> {
        let mut state = self.plain_state(true, watch)?;
        moved::find(self, &mut state, watch)?;
        Ok(state)
    }

    /// Looks at the state without joining files that got another place.
    pub(crate) fn plain_state(
        &self,
        with_ignored: bool,
        watch: &Watch<'_>,
    ) -> Result<State, GitError> {
        let mut order = Order::look(&[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
            "--find-renames",
        ]);
        if with_ignored {
            order = order.fixed("--ignored=matching");
        }
        let answer = reader::read(&self.ask(order, watch)?).ok_or(Problem::StrangeAnswer)?;
        let head = match (answer.branch, answer.last) {
            (Some(name), last) if name.foreign().raw() != "(detached)" => {
                Head::Branch { name, last }
            }
            // A branch can have this name too.
            (Some(name), Some(last)) => {
                let order = Order::look(&["symbolic-ref", "--quiet", "HEAD"]);
                if self.run(order, watch)?.ended.went_well() {
                    Head::Branch {
                        name,
                        last: Some(last),
                    }
                } else {
                    Head::Commit(last)
                }
            }
            _ => return Err(Problem::StrangeAnswer.into()),
        };
        let mut going_on = what_goes_on(self, watch)?;
        if let Some(GoingOn::Rebase { unsure, lost, .. }) = &mut going_on {
            match began(self, &answer.files, watch)? {
                Began::Unsure(_, step) => *unsure = Some(step),
                Began::Lost(steps) => *lost = Some(steps),
                Began::Done | Began::Past | Began::Open(_) => {}
            }
        }
        Ok(State {
            head,
            upstream: answer.upstream,
            going_on,
            files: answer.files,
            left_behind: self.left_behind(watch)?,
            repositories: answer.repositories,
            ignored: answer.ignored,
            fetched: self
                .inside()
                .join("FETCH_HEAD")
                .metadata()
                .and_then(|file| file.modified())
                .ok(),
        })
    }
}
