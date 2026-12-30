// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use wrensmith_process::Word;

use super::switching::{is_taken, switching};
use super::{Branch, Place, WithoutBranch};
use crate::names::BranchName;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch, Words};

/// So many names go to Git at once. Windows takes a command of 32,767 signs.
const AT_ONCE: usize = 50;

/// What came of cleaning up.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct CleanedUp {
    /// The branches that are gone. [`Branch::last`] brings one back, with
    /// [`Repository::make_branch`] and [`Place::Commit`].
    pub deleted: Vec<Branch>,
    /// The ones that stayed, because they are open, changed or not merged any more.
    pub kept: Vec<BranchName>,
}

impl Repository {
    /// Makes a branch that starts at a place, and does not open it.
    ///
    /// A branch with the same name as one on a server belongs to that one.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NameTaken`], [`Problem::NoSuchPlace`] or another problem.
    pub fn make_branch(
        &self,
        name: &BranchName,
        start: &Place,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let found = self.commit_at(start.commit_word(), watch)?;
        found.ok_or(Problem::NoSuchPlace)?;
        let order = Order::work(&["branch"]).fixed(self.tracking(name, start, watch)?);
        let order = order
            .word(Word::name(name.foreign())?)
            .word(start_word(start));
        let done = self.run(order, watch)?;
        if done.ended.went_well() {
            Ok(())
        } else if is_taken(done.words.raw()) {
            Err(GitError::with_words(Problem::NameTaken, done.words))
        } else {
            Err(GitError::after(done))
        }
    }

    /// Makes a branch and opens it, with the same care as [`Repository::switch`].
    ///
    /// In a repository without a commit it only gives the first branch its name.
    ///
    /// # Errors
    ///
    /// Returns the problems of [`Repository::make_branch`] and [`Repository::switch`].
    pub fn make_and_open_branch(
        &self,
        name: &BranchName,
        start: &Place,
        without_branch: WithoutBranch,
        watch: &Watch<'_>,
    ) -> Result<Words, GitError> {
        let order = switching()
            .fixed("--create")
            .word(Word::name(name.foreign())?);
        if *start == Place::Here {
            // Nothing changes on the disk, and the new branch leads to the present commit.
            let done = self.run(order, watch)?;
            return if done.ended.went_well() {
                Ok(done.words)
            } else {
                Err(self.why_not(done, start, watch))
            };
        }
        let order = order
            .fixed(self.tracking(name, start, watch)?)
            .word(start_word(start));
        self.go(order, start, without_branch, watch)
    }

    /// Says whether a new branch belongs to the place where it starts. A new branch from `origin/main`
    /// does not, because a push would then go to `main`.
    fn tracking(
        &self,
        name: &BranchName,
        start: &Place,
        watch: &Watch<'_>,
    ) -> Result<&'static str, GitError> {
        Ok(match start {
            Place::OnServer(on_server) if self.name_without_server(on_server, watch)? == *name => {
                "--track"
            }
            _ => "--no-track",
        })
    }

    /// Gives a branch another name. It still belongs to the same branch on a server.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NameTaken`], [`Problem::NoSuchPlace`] or another problem.
    pub fn rename_branch(
        &self,
        old: &BranchName,
        new: &BranchName,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let place = Place::Branch(old.clone());
        self.commit_at(place.word(), watch)?
            .ok_or(Problem::NoSuchPlace)?;
        let order = Order::work(&["branch", "--move"])
            .word(Word::name(old.foreign())?)
            .word(Word::name(new.foreign())?);
        let done = self.run(order, watch)?;
        if done.ended.went_well() {
            Ok(())
        } else {
            Err(self.why_not(done, &place, watch))
        }
    }

    /// Deletes a branch on this computer, and returns it. [`Branch::last`] brings it back.
    ///
    /// `also_unmerged` says that the person wants that although no other branch, here or on a server, has
    /// all of its commits.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NotMerged`], [`Problem::BranchInUse`], [`Problem::NoSuchPlace`] or another
    /// problem. The branch is still there then.
    pub fn delete_branch(
        &self,
        name: &BranchName,
        also_unmerged: bool,
        watch: &Watch<'_>,
    ) -> Result<Branch, GitError> {
        let branch = self.branch(name, watch)?;
        if branch.is_open || branch.open_in.is_some() {
            return Err(Problem::BranchInUse(name.clone()).into());
        }
        if !also_unmerged {
            // Git only looks at its own upstream and at what is open now.
            let order = Order::look(&["for-each-ref", "--count=2", "--format=%(refname)"]);
            let order = order.fixed("--contains").word(branch.last.word());
            let order = order.fixed("refs/heads/").fixed("refs/remotes/");
            let names = self.ask(order, watch)?;
            let names = String::from_utf8_lossy(&names);
            let own = format!("refs/heads/{}", name.foreign().raw());
            if names.lines().all(|name| name == own) {
                let not_merged = Problem::NotMerged {
                    branch: name.clone(),
                    last: branch.last,
                };
                return Err(not_merged.into());
            }
        }
        let order = Order::work(&["branch", "--delete", "--force", "--quiet"]);
        let done = self.run(order.word(Word::name(name.foreign())?), watch)?;
        if done.ended.went_well() {
            Ok(branch)
        } else {
            Err(self.why_not(done, &Place::Branch(name.clone()), watch))
        }
    }

    /// Deletes merged branches that the person chose from [`Repository::branches`].
    ///
    /// Each one is looked at again. A branch that is open, that changed since the list or that is not merged
    /// any more stays.
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when Git gives no answer. Some branches can be gone then.
    pub fn clean_up(&self, chosen: &[Branch], watch: &Watch<'_>) -> Result<CleanedUp, GitError> {
        let now = self.branches(watch)?;
        let may_go = |branch: &&Branch| {
            now.here.iter().any(|known| {
                known.name == branch.name
                    && known.last == branch.last
                    && known.is_merged
                    && !known.is_open
                    && known.open_in.is_none()
            })
        };
        let (going, staying): (Vec<&Branch>, Vec<&Branch>) = chosen.iter().partition(may_go);
        for some in going.chunks(AT_ONCE) {
            let names: Result<Vec<Word>, _> = some
                .iter()
                .map(|branch| Word::name(branch.name.foreign()))
                .collect();
            let order = Order::work(&["branch", "--delete", "--force", "--quiet"]).words(names?);
            // One that Git keeps shows in the next list.
            self.run(order, watch)?;
        }
        let left = self.branches(watch)?.here;
        let left: BTreeSet<&BranchName> = left.iter().map(|branch| &branch.name).collect();
        let (kept, deleted): (Vec<&Branch>, Vec<&Branch>) = going
            .into_iter()
            .partition(|branch| left.contains(&branch.name));
        let kept = staying.into_iter().chain(kept);
        Ok(CleanedUp {
            deleted: deleted.into_iter().cloned().collect(),
            kept: kept.map(|branch| branch.name.clone()).collect(),
        })
    }
}

/// Git only makes a branch belong to another one when it gets the name of that one.
fn start_word(start: &Place) -> Word {
    match start {
        Place::OnServer(_) => start.word(),
        _ => start.commit_word(),
    }
}
