// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::InCheckpoint;
use crate::names::{BranchName, CommitId, RepoPath};
use crate::on_disk::OnDisk;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch};
use crate::state::{
    Before, Change, ChangedFile, FileKind, GoingOn, InIndex, State, commit_before, what_goes_on,
};

/// How to leave what Git is in the middle of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Leaving {
    /// Everything is as before it began.
    GoBack,
    /// The commits that are done stay, and only the present one goes. Copied and undone commits have this,
    /// and patches.
    KeepWhatIsDone,
}

/// Leaving, with everything that goes. Show it to the person, and give it to [`Repository::leave`] after a
/// yes.
#[derive(Clone, Debug)]
pub struct ToLeave {
    how: Leaving,
    index_can_go: bool,
    goes: BTreeSet<RepoPath>,
    commits: Vec<NamedCommit>,
}

/// A commit that no branch, no tag and no server has afterwards. Git deletes it after some weeks.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct NamedCommit {
    /// Its number, which still leads to it for some weeks.
    pub commit: CommitId,
    /// The first line of its message.
    pub title: Foreign<String>,
}

impl ToLeave {
    /// Returns the files that change or are deleted, in the order of their paths.
    pub fn goes(&self) -> impl Iterator<Item = &RepoPath> {
        self.goes.iter()
    }

    /// Returns the commits that go, the newest one first. Git made some of them on the way, and others can be
    /// the own work of the person.
    #[must_use]
    pub fn commits(&self) -> &[NamedCommit] {
        &self.commits
    }
}

/// What there is to leave at one moment.
struct Look {
    state: State,
    going_on: GoingOn,
    before: Before,
    what: ToLeave,
}

/// Says no when only the index has a version of a file, and nobody agreed to lose it.
pub(super) fn only_in_index(state: &State, can_go: bool) -> Result<(), GitError> {
    let more = state.files.iter();
    let more = more.filter(|file| !can_go && file.index == InIndex::Another);
    let more: Vec<RepoPath> = more.map(|file| file.path.clone()).collect();
    if more.is_empty() {
        Ok(())
    } else {
        Err(Problem::IndexHasMore(more).into())
    }
}

impl Repository {
    /// Returns what stands where files change. A file that Git does not know stays where it is, and for the
    /// others something can stand in their place that Git does not know.
    pub(super) fn changed_on_disk(&self, state: &State) -> BTreeSet<RepoPath> {
        let mut found = BTreeSet::new();
        for file in &state.files {
            if file.kind == FileKind::Repository
                || (file.change == Change::New && file.index == InIndex::Nothing)
            {
                continue;
            }
            found.extend(OnDisk::at(&file.path, self.top(), usize::MAX).files());
            if let Change::Moved { from } = &file.change {
                found.extend(OnDisk::at(from, self.top(), usize::MAX).files());
            }
        }
        found
    }

    /// Finds out what goes when the person leaves what Git is in the middle of. It changes nothing.
    ///
    /// `index_can_go` says that a version may go that only the index has.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NothingGoesOn`], [`Problem::IndexHasMore`], or another problem. A merge, a rebase
    /// and a bisect have nothing to keep, and are [`Problem::GoingOn`] with [`Leaving::KeepWhatIsDone`].
    /// [`Problem::HeadMoved`] comes for patches when somebody made a commit since the last one. Git does not
    /// go back then, and keeping what is done is the way.
    pub fn to_leave(
        &self,
        how: Leaving,
        index_can_go: bool,
        watch: &Watch<'_>,
    ) -> Result<ToLeave, GitError> {
        Ok(self.look_at_leaving(how, index_can_go, watch)?.what)
    }

    fn look_at_leaving(
        &self,
        how: Leaving,
        index_can_go: bool,
        watch: &Watch<'_>,
    ) -> Result<Look, GitError> {
        let state = self.plain_state(false, watch)?;
        let going_on = state.going_on.clone().ok_or(Problem::NothingGoesOn)?;
        let before = commit_before(self, &going_on, watch)?;
        let nothing = ToLeave {
            how,
            index_can_go,
            goes: BTreeSet::new(),
            commits: Vec::new(),
        };
        if how == Leaving::KeepWhatIsDone {
            match &going_on {
                // Everything up to here is in commits, and Git only forgets its list.
                GoingOn::MoreToCome { .. } => {
                    return Ok(Look {
                        state,
                        going_on,
                        before,
                        what: nothing,
                    });
                }
                GoingOn::CherryPick | GoingOn::Revert | GoingOn::Patches => {}
                _ => return Err(Problem::GoingOn(going_on).into()),
            }
        }
        only_in_index(&state, index_can_go)?;
        let commits = if how == Leaving::GoBack {
            if going_on == GoingOn::Patches && !before.by_itself {
                return Err(Problem::HeadMoved.into());
            }
            self.lost_from(&state, before.to.as_ref(), watch)?
        } else {
            Vec::new()
        };
        let what = ToLeave {
            goes: self.changed_on_disk(&state),
            commits,
            ..nothing
        };
        Ok(Look {
            state,
            going_on,
            before,
            what,
        })
    }

    /// Lists the commits that nothing leads to after going back.
    fn lost_from(
        &self,
        state: &State,
        to: Option<&CommitId>,
        watch: &Watch<'_>,
    ) -> Result<Vec<NamedCommit>, GitError> {
        let (Some(to), Some(_)) = (to, state.head.last()) else {
            return Ok(Vec::new());
        };
        // This branch goes back too, so it keeps nothing.
        let goes_back: Option<&BranchName> = match &state.going_on {
            Some(GoingOn::Rebase { branch, .. }) => branch.as_ref(),
            Some(GoingOn::Bisect) => None,
            _ => state.head.branch(),
        };
        self.lost(vec![Word::fixed("HEAD")], to, goes_back, watch)
    }

    /// Lists the commits before these that neither this one nor a branch, a tag or a server has.
    pub(super) fn lost(
        &self,
        from: Vec<Word>,
        to: &CommitId,
        goes_back: Option<&BranchName>,
        watch: &Watch<'_>,
    ) -> Result<Vec<NamedCommit>, GitError> {
        let order = Order::look(&["log", "-z", "--no-show-signature", "--format=%H %s"]);
        let mut order = order.words(from).fixed("--not").word(to.word());
        if let Some(branch) = goes_back {
            order = order.word(Word::behind("--exclude=", branch.foreign()));
        }
        let order = order.fixed("--branches").fixed("--tags").fixed("--remotes");
        let answer = self.ask(order, watch)?;
        Ok(named_in(&answer))
    }

    /// Returns those of these commits that this one does not lead to.
    pub(super) fn not_in(
        &self,
        commits: BTreeSet<CommitId>,
        last: &CommitId,
        watch: &Watch<'_>,
    ) -> Result<BTreeSet<CommitId>, GitError> {
        if commits.is_empty() {
            return Ok(commits);
        }
        let order = Order::look(&["rev-list"]);
        let order = order.words(commits.iter().map(CommitId::word));
        let answer = self.ask(order.fixed("--not").word(last.word()), watch)?;
        let answer = String::from_utf8_lossy(&answer);
        let found: BTreeSet<CommitId> = answer.lines().filter_map(CommitId::read).collect();
        Ok(commits.intersection(&found).cloned().collect())
    }

    /// Returns these commits with their titles, each one once.
    pub(super) fn named<'a>(
        &self,
        commits: impl Iterator<Item = &'a CommitId>,
        watch: &Watch<'_>,
    ) -> Result<Vec<NamedCommit>, GitError> {
        let words: Vec<Word> = commits.map(CommitId::word).collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let order = Order::look(&["log", "-z", "--no-show-signature", "--no-walk"]);
        let answer = self.ask(order.fixed("--format=%H %s").words(words), watch)?;
        Ok(named_in(&answer))
    }

    /// Leaves what Git is in the middle of.
    ///
    /// Changes that were made since it began are lost, also those in files that had nothing to do with it,
    /// so this needs a checkpoint of all changed files. Ask the person before, with the files and the
    /// commits of [`Repository::to_leave`].
    ///
    /// It returns commits that another program made in the very last moment and that went too. Show them, so
    /// that the person can make a branch for them.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::ChangedMeanwhile`] when more goes than the person saw,
    /// [`Problem::NotInCheckpoint`], [`Problem::WouldOverwrite`] or a problem of [`Repository::to_leave`].
    /// With [`Problem::HeadMoved`] another program made a commit in the same moment, and something of this
    /// can still be there.
    pub fn leave(
        &self,
        what: &ToLeave,
        checkpoint: &impl InCheckpoint,
        watch: &Watch<'_>,
    ) -> Result<Vec<NamedCommit>, GitError> {
        let Look {
            state,
            going_on,
            before,
            what: now,
        } = self.look_at_leaving(what.how, what.index_can_go, watch)?;
        let unseen: Vec<RepoPath> = now.goes.difference(&what.goes).cloned().collect();
        let is_unseen = |commit: &NamedCommit| !what.commits.contains(commit);
        if !unseen.is_empty() || now.commits.iter().any(is_unseen) {
            return Err(Problem::ChangedMeanwhile(unseen).into());
        }
        self.all_kept(&now.goes, checkpoint)?;

        let _unfinished = self.runner().begin()?;
        let last = state.head.last();
        let only_forgets =
            matches!(going_on, GoingOn::MoreToCome { .. }) && what.how == Leaving::KeepWhatIsDone;
        if !only_forgets {
            self.let_the_index_go(&state, watch)?;
        }
        let to = before.to.as_ref().filter(|_| what.how == Leaving::GoBack);
        if let Some(to) = to {
            // All of these write over an ignored file without a word.
            self.nothing_in_the_way(last, to, None, watch)?;
        }
        for order in orders(&going_on, what.how, &before, last.is_some()) {
            let done = self.run_on_files(order.logged(), to, &watch.without_stop())?;
            done.well()?;
        }
        let watch = watch.without_stop();
        self.has_left(&going_on, to.or(last), &watch)?;
        let (Some(to), Some(last)) = (to, last) else {
            return Ok(Vec::new());
        };
        let since = self.head_since(last, &watch)?;
        if since.is_empty() {
            return Ok(Vec::new());
        }
        let known: BTreeSet<&CommitId> = what.commits.iter().map(|lost| &lost.commit).collect();
        let from = since.iter().map(CommitId::word).collect();
        let mut late = self.lost(from, to, None, &watch)?;
        late.retain(|lost| lost.commit != *last && !known.contains(&lost.commit));
        Ok(late)
    }

    /// Git says that everything went well also when it did not go back.
    fn has_left(
        &self,
        what: &GoingOn,
        to: Option<&CommitId>,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let is_the_same =
            |now: &GoingOn| std::mem::discriminant(now) == std::mem::discriminant(what);
        let goes_on = what_goes_on(self, watch)?;
        if goes_on.as_ref().is_some_and(is_the_same) || self.last(watch)?.as_ref() != to {
            Err(Problem::HeadMoved.into())
        } else {
            Ok(())
        }
    }

    /// Git leaves nothing when a file has one version in the index and another one on the disk.
    pub(super) fn let_the_index_go(
        &self,
        state: &State,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let more = state.files.iter();
        let more = more.filter(|file: &&ChangedFile| file.index == InIndex::Another);
        let entries: Vec<_> = more.flat_map(crate::commit::whole).collect();
        self.put_into_index(&entries, None, watch)
    }
}

/// Reads lines with a number and a title.
fn named_in(answer: &[u8]) -> Vec<NamedCommit> {
    let answer = String::from_utf8_lossy(answer);
    let commits = answer.split('\0').filter_map(|line| {
        let (commit, title) = line.split_once(' ')?;
        Some(NamedCommit {
            commit: CommitId::read(commit)?,
            title: title.into(),
        })
    });
    commits.collect()
}

/// Returns the commands that leave.
fn orders(going_on: &GoingOn, how: Leaving, before: &Before, has_commits: bool) -> Vec<Order> {
    let reset = |to: Option<&CommitId>| {
        let order = Order::work(&["reset", "--quiet", "--merge"]);
        match to {
            Some(to) => order.word(to.word()),
            None => order,
        }
    };
    let picks = match going_on {
        GoingOn::Merge => return vec![Order::work(&["merge", "--abort"])],
        GoingOn::Rebase { .. } => return vec![Order::work(&["rebase", "--abort"])],
        GoingOn::Bisect => return vec![Order::work(&["bisect", "reset"])],
        GoingOn::Patches => "am",
        GoingOn::CherryPick | GoingOn::MoreToCome { undoes: false, .. } => "cherry-pick",
        GoingOn::Revert | GoingOn::MoreToCome { undoes: true, .. } => "revert",
    };
    let quit = Order::work(&[picks, "--quit"]);
    match (how, going_on) {
        (Leaving::KeepWhatIsDone, GoingOn::MoreToCome { .. }) => vec![quit],
        (Leaving::KeepWhatIsDone, _) => vec![reset(None), quit],
        // `--abort` refuses that on a branch without commits.
        (Leaving::GoBack, _) if !has_commits => vec![reset(None), quit],
        // `--abort` does these two, but only when nobody made a commit since the last step of Git. The person
        // saw those commits and said yes.
        (Leaving::GoBack, _) if !before.by_itself => vec![reset(before.to.as_ref()), quit],
        (Leaving::GoBack, _) => vec![Order::work(&[picks, "--abort"])],
    }
}
