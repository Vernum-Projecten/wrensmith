// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use wrensmith_process::Word;

use super::Place;
use crate::names::{BranchName, CommitId, RemoteName};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Done, Order, Watch, Words};
use crate::state::{GoingOn, what_goes_on};

/// What to do with commits that belong to no branch, when something else opens.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WithoutBranch {
    /// Do not open anything else then.
    Refuse,
    /// Leave them. Only their numbers lead to them, and Git deletes them after some weeks.
    Leave,
}

impl Repository {
    /// Opens a branch, or a commit without one.
    ///
    /// Changed files come along. When one of them, or a file that Git ignores, would be written over,
    /// nothing happens. For a [`Place::OnServer`] a branch here is made that belongs to it.
    ///
    /// Text that is not saved yet in an editor is not known here. Save it first. It returns what Git and a
    /// hook said.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::WouldOverwrite`], [`Problem::NoBranchLeadsHere`], [`Problem::GoingOn`],
    /// [`Problem::BranchInUse`], [`Problem::NoSuchPlace`] or another problem. Everything is as it was then.
    pub fn switch(
        &self,
        to: &Place,
        without_branch: WithoutBranch,
        watch: &Watch<'_>,
    ) -> Result<Words, GitError> {
        let order = match to {
            Place::Here => return Ok(Words::default()),
            Place::Branch(name) => {
                // Git would take a name that it does not know for one on a server.
                let known = self.commit_at(to.word(), watch)?;
                known.ok_or(Problem::NoSuchPlace)?;
                switching()
                    .fixed("--no-guess")
                    .word(Word::name(name.foreign())?)
            }
            Place::OnServer(on_server) => {
                let name = self.name_without_server(on_server, watch)?;
                switching()
                    .fixed("--track")
                    .fixed("--create")
                    .word(Word::name(name.foreign())?)
                    .word(to.word())
            }
            Place::Tag(_) | Place::Commit(_) => {
                switching().fixed("--detach").word(to.commit_word())
            }
        };
        self.go(order, to, without_branch, watch)
    }

    /// Goes to another commit after all checks.
    pub(super) fn go(
        &self,
        order: Order,
        to: &Place,
        without_branch: WithoutBranch,
        watch: &Watch<'_>,
    ) -> Result<Words, GitError> {
        match what_goes_on(self, watch)? {
            None | Some(GoingOn::Bisect) => {}
            Some(going_on) => return Err(Problem::GoingOn(going_on).into()),
        }
        let target = self.commit_at(to.commit_word(), watch)?;
        let target = target.ok_or(Problem::NoSuchPlace)?;
        let from = self.last(watch)?;
        if let (WithoutBranch::Refuse, Some(from)) = (without_branch, &from) {
            self.a_branch_leads_to(from, watch)?;
        }
        self.nothing_in_the_way(from.as_ref(), &target, None, watch)?;
        // Stopping halfway would leave files of both, so this step goes to its end, also when the app ends.
        let done = self.run_on_files(order, Some(&target), &watch.without_stop())?;
        // This hook cannot change anything any more, and its code is still the one of the command.
        // https://git-scm.com/docs/githooks#_post_checkout
        let is_done = done.failed_hook.as_deref() == Some("post-checkout");
        if done.ended.went_well() || is_done {
            return Ok(done.words);
        }
        Err(self.why_not(done, to, watch))
    }

    /// Makes sure that the present commit stays in sight when something else opens.
    fn a_branch_leads_to(&self, commit: &CommitId, watch: &Watch<'_>) -> Result<(), GitError> {
        let order = Order::look(&["symbolic-ref", "--quiet", "HEAD"]);
        if self.run(order, watch)?.ended.went_well() {
            return Ok(());
        }
        let order = Order::look(&["for-each-ref", "--count=1", "--format=x", "--contains"]);
        if self.ask(order.word(commit.word()), watch)?.is_empty() {
            let commit = commit.clone();
            Err(Problem::NoBranchLeadsHere { commit }.into())
        } else {
            Ok(())
        }
    }

    /// Finds the problem after Git refused to go to a place.
    pub(crate) fn why_not(&self, done: Done, to: &Place, watch: &Watch<'_>) -> GitError {
        let words = done.words.raw();
        let has = |text: &str| words.contains(text);
        if has("would be overwritten") || has("not uptodate") || has("would be removed") {
            return match self.changed_and_coming(to, watch) {
                Ok(files) => GitError::with_words(Problem::WouldOverwrite(files), done.words),
                // The first problem says more than that of the question about it.
                Err(_) => GitError::with_words(Problem::WouldOverwrite(Vec::new()), done.words),
            };
        }
        match to {
            Place::Branch(name)
                if has("already checked out at") || has("already used by worktree") =>
            {
                GitError::with_words(Problem::BranchInUse(name.clone()), done.words)
            }
            _ if is_taken(words) => GitError::with_words(Problem::NameTaken, done.words),
            _ => GitError::after(done),
        }
    }

    /// Takes the name of the server from the front of `origin/feature/night`.
    pub(super) fn name_without_server(
        &self,
        name: &BranchName,
        watch: &Watch<'_>,
    ) -> Result<BranchName, GitError> {
        let whole = name.foreign().raw();
        let servers = self.server_names(watch)?;
        // The name of a server can hold a slash, so the longest one that fits counts.
        let fits = |server: &RemoteName| {
            let rest = whole.strip_prefix(server.foreign().raw().as_str())?;
            rest.strip_prefix('/').map(ToOwned::to_owned)
        };
        let found = servers.iter().filter_map(fits).min_by_key(String::len);
        let found = found.ok_or(Problem::NoSuchPlace)?;
        Ok(BranchName::new(&found).map_err(|_odd| Problem::OddName)?)
    }
}

/// The start of every command that opens something else.
///
/// Without `--quiet` Git would list the changed files at the end, and ask each repository in the project
/// what changed there. <https://git-scm.com/docs/git-switch>
pub(super) fn switching() -> Order {
    Order::work(&[
        "switch",
        "--quiet",
        "--no-overwrite-ignore",
        "--no-recurse-submodules",
    ])
}

/// Says whether Git refused because there is a branch with this name, or one that needs it as a folder.
pub(super) fn is_taken(words: &str) -> bool {
    words.contains("already exists") || words.contains("exists; cannot create")
}
