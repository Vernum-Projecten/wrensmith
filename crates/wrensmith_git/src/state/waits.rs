// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the changes that wait for a commit are those of the step that Git stopped in.
//!
//! When Git goes on, it commits whatever the index has, with the message and the author of the step. The files in
//! its folder say which step that is. They do not say whether anything of it is left: `git restore` leaves them
//! all, and `git reset` only some. So the index is held against what the step changes.
//!
//! This cannot tell another change in a file of the step from its solution. And a solution that by right leaves
//! every file as it is looks like a step that was thrown away. Then the person is asked.

use std::collections::BTreeSet;

use wrensmith_process::Word;

use super::file::ChangedFile;
use super::plan::text;
use crate::names::{CommitId, RepoPath};
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, SUBMODULES_TOO, Watch};

/// How much of a step is in the changes. More of it is greater.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Holds {
    /// None of its files.
    Nothing,
    /// Some of its files. Another one is as if the step was never made, and only the step changed it.
    Partly,
    /// All that Git needs to end it.
    Whole,
}

/// Which way a commit is used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Way {
    /// It is made once more.
    Copied,
    /// It is taken back.
    Undone,
    /// A branch that ends there is joined.
    Joined,
}

/// Returns the last commit, or the empty tree on a branch without commits.
pub(super) fn last_or_nothing(
    repository: &Repository,
    watch: &Watch<'_>,
) -> Result<Word, GitError> {
    match repository.last(watch)? {
        Some(last) => Ok(last.word()),
        None => repository.empty_tree(watch),
    }
}

/// Lists what differs from the last commit, in the index or in a file that Git knows.
pub(super) fn changed(
    repository: &Repository,
    files: &[ChangedFile],
    watch: &Watch<'_>,
) -> Result<BTreeSet<RepoPath>, GitError> {
    let order = Order::look(&[
        "diff-index",
        "--cached",
        "-z",
        "--name-only",
        "--no-renames",
    ]);
    let order = order.fixed(SUBMODULES_TOO);
    let order = order.word(last_or_nothing(repository, watch)?);
    let mut found = paths(&repository.ask(order, watch)?);
    let known = files.iter().filter(|file| file.is_known());
    found.extend(known.map(|file| file.path.clone()));
    Ok(found)
}

/// Says how much of a step is in these changes.
pub(super) fn holds(
    repository: &Repository,
    commit: &CommitId,
    way: Way,
    changed: &BTreeSet<RepoPath>,
    watch: &Watch<'_>,
) -> Result<Holds, GitError> {
    let mut most = Holds::Nothing;
    let last = last_or_nothing(repository, watch)?;
    for (from, to) in sides(repository, commit, way, watch)? {
        let step = between(repository, &from, &to, watch)?;
        let since = between(repository, &from, &last, watch)?;
        let moved = moved(repository, &from, &last, watch)?;
        let is_there = |path: &&RepoPath| {
            changed.contains(*path) || moved.places_of(path).any(|place| changed.contains(&place))
        };
        let (there, gone): (Vec<&RepoPath>, Vec<&RepoPath>) = step.iter().partition(is_there);
        // Where both sides changed a file, the person can take ours as it is.
        let is_ours = gone.iter().all(|path| since.contains(*path));
        most = most.max(match (there.is_empty(), is_ours) {
            (true, _) => Holds::Nothing,
            (false, false) => Holds::Partly,
            (false, true) => Holds::Whole,
        });
    }
    Ok(most)
}

/// Returns from where to where the commit leads. For one that joins branches, each of them can be meant.
fn sides(
    repository: &Repository,
    commit: &CommitId,
    way: Way,
    watch: &Watch<'_>,
) -> Result<Vec<(Word, Word)>, GitError> {
    if way == Way::Joined {
        let order = Order::look(&["merge-base", "HEAD"]).word(commit.word());
        let done = repository.run(order, watch)?;
        // Two branches with nothing in common have no such commit.
        let base = CommitId::read(String::from_utf8_lossy(&done.output).trim());
        let base = base.map_or_else(|| repository.empty_tree(watch), |base| Ok(base.word()))?;
        return Ok(vec![(base, commit.word())]);
    }
    let order = Order::look(&["rev-list", "--no-walk", "--parents"]).word(commit.word());
    let line = repository.line(order, watch)?;
    let mut parents: Vec<Word> = line
        .split(' ')
        .skip(1)
        .filter_map(CommitId::read)
        .map(|parent| parent.word())
        .collect();
    if parents.is_empty() {
        parents.push(repository.empty_tree(watch)?);
    }
    let sides = parents.into_iter().map(|parent| match way {
        Way::Undone => (commit.word(), parent),
        Way::Copied | Way::Joined => (parent, commit.word()),
    });
    Ok(sides.collect())
}

fn between(
    repository: &Repository,
    from: &Word,
    to: &Word,
    watch: &Watch<'_>,
) -> Result<BTreeSet<RepoPath>, GitError> {
    let order = Order::look(&["diff-tree", "-r", "-z", "--name-only", "--no-renames"])
        .fixed(SUBMODULES_TOO)
        .word(from.clone())
        .word(to.clone());
    Ok(paths(&repository.ask(order, watch)?))
}

fn paths(answer: &[u8]) -> BTreeSet<RepoPath> {
    let names = answer.split(|byte| *byte == 0);
    let names = names.filter(|name| !name.is_empty());
    names.map(RepoPath::from_git).collect()
}

/// Files that got another place on the branch where the step goes. Git makes the step in the new place.
struct Moved(Vec<(RepoPath, RepoPath)>);

fn moved(
    repository: &Repository,
    from: &Word,
    to: &Word,
    watch: &Watch<'_>,
) -> Result<Moved, GitError> {
    let order = Order::look(&["diff-tree", "-r", "-z", "--name-status", "--find-renames"])
        .fixed("--diff-filter=R")
        .word(from.clone())
        .word(to.clone());
    let answer = repository.ask(order, watch)?;
    let mut names = answer.split(|byte| *byte == 0);
    let mut found = Vec::new();
    // A letter with a number, the old name and the new one.
    while let (Some(_letter), Some(old), Some(new)) = (names.next(), names.next(), names.next()) {
        found.push((RepoPath::from_git(old), RepoPath::from_git(new)));
    }
    Ok(Moved(found))
}

impl Moved {
    /// Returns where Git can put a file of the step. A new file goes along when its folder got another name.
    fn places_of(&self, path: &RepoPath) -> impl Iterator<Item = RepoPath> {
        self.0.iter().filter_map(move |(old, new)| {
            if old == path {
                return Some(new.clone());
            }
            let parts = |path: &RepoPath| -> Vec<Vec<u8>> {
                let whole = path.foreign().raw().as_os_str().as_encoded_bytes();
                whole
                    .split(|byte| *byte == b'/')
                    .map(<[u8]>::to_vec)
                    .collect()
            };
            let (mut old, mut new, path) = (parts(old), parts(new), parts(path));
            while old.last().is_some() && old.last() == new.last() {
                old.pop();
                new.pop();
            }
            let below = path.strip_prefix(old.as_slice())?;
            new.extend(below.iter().cloned());
            Some(RepoPath::from_git(&new.join(&b'/')))
        })
    }
}

/// Says whether Git still has the message for the step of a rebase that began last.
///
/// It is no proof that the step is there. But `git reset`, `git stash` and a commit remove it, so without it the
/// person is asked.
pub(super) fn has_its_message(repository: &Repository) -> bool {
    let [next, own] = ["MERGE_MSG", "rebase-merge/message"].map(|name| text(repository, name));
    // The first one can have a list of the conflicts and a signature behind it.
    next.zip(own)
        .is_some_and(|(next, own)| next.starts_with(own.trim_end()))
}

/// Returns the commit of the step in which a rebase with `--apply` stopped.
///
/// Patches from a mail have none.
pub(super) fn of_apply(repository: &Repository) -> Option<CommitId> {
    super::plan::number(repository, "rebase-apply/original-commit")
}

/// Says whether Git shortens a commit message, because it takes a line for a comment, or refuses it as empty.
pub(super) fn is_changed_by_git(
    repository: &Repository,
    commit: &CommitId,
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let order = Order::look(&["show", "--no-patch", "--no-show-signature", "--format=%B"]);
    let message = repository.ask(order.word(commit.word()), watch)?;
    is_shortened(repository, &message, watch)
}

/// Says whether Git takes the whole message of a commit for comments.
pub(super) fn is_comment(
    repository: &Repository,
    commit: &CommitId,
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let order = Order::look(&["show", "--no-patch", "--no-show-signature", "--format=%B"]);
    let message = repository.ask(order.word(commit.word()), watch)?;
    let order = Order::look(&["stripspace", "--strip-comments"]).input(message);
    Ok(repository.ask(order, watch)?.is_empty())
}

/// Says the same about the text of a message.
pub(super) fn is_shortened(
    repository: &Repository,
    message: &[u8],
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let clean = |order: Order| repository.ask(order.input(message.to_vec()), watch);
    let without = clean(Order::look(&["stripspace", "--strip-comments"]))?;
    Ok(without.is_empty() || clean(Order::look(&["stripspace"]))? != without)
}
