// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::Path;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::began::began;
use super::lists::LostSteps;
use super::plan::{Began, OpenStep, Step, picks};
use crate::names::{BranchName, CommitId};
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// What Git is in the middle of. It waits for the person to go on or to leave it.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum GoingOn {
    /// Two branches are joined. A commit ends it.
    Merge,
    /// Commits get a new place, one after the other.
    Rebase {
        /// The branch whose commits they are. Nothing is open until the end.
        branch: Option<BranchName>,
        /// Which commit it is at, and how many there are.
        at: Option<(u64, u64)>,
        /// A step, when nothing tells whether it is done. See
        /// [`Problem::IsItDone`](crate::Problem::IsItDone).
        unsure: Option<OpenStep>,
        /// Steps that no list of Git has any more. See
        /// [`Problem::StepsAreLost`](crate::Problem::StepsAreLost).
        lost: Option<LostSteps>,
    },
    /// Patches from an e-mail are added, with `git am` in a terminal.
    Patches,
    /// A commit of another branch is copied. A commit ends it.
    CherryPick,
    /// A commit is undone with a new one. A commit ends it.
    Revert,
    /// Several commits are copied or undone, and nothing holds up the next one. [`Repository::go_on`] makes
    /// those that still have to come.
    MoreToCome {
        /// Whether they are undone. Otherwise they are copied.
        undoes: bool,
        /// How many certainly still have to come.
        left: usize,
        /// The commit before them, when nothing tells whether it is made. The history can have it with
        /// other changes and another message. See [`Problem::IsItDone`](crate::Problem::IsItDone).
        unsure: Option<OpenStep>,
    },
    /// The person looks for the commit that broke something, with `git bisect` in a terminal.
    Bisect,
}

impl GoingOn {
    /// Says whether a commit of everything in the index ends it.
    #[must_use]
    pub const fn ends_with_a_commit(&self) -> bool {
        matches!(self, Self::Merge | Self::CherryPick | Self::Revert)
    }
}

/// More than any of the small files has that are read here.
const MOST: u64 = 4096;

/// Looks at the files that Git leaves in its folder, as its own prompt for a shell does.
///
/// <https://github.com/git/git/blob/v2.98.0/contrib/completion/git-prompt.sh>
pub(crate) fn look(
    repository: &Repository,
    watch: &Watch<'_>,
) -> Result<Option<GoingOn>, GitError> {
    repository.bring_back_picked(watch);
    let folder = repository.inside();
    let has = |name: &str| folder.join(name).exists();
    let rebase = |part: &str, at: &str, all: &str| {
        let part = folder.join(part);
        let number = |name: &str| text(&part.join(name))?.parse().ok();
        let branch = text(&part.join("head-name"));
        let branch = branch.and_then(|name| {
            let name = name.strip_prefix("refs/heads/")?;
            Some(BranchName::from_git(name))
        });
        GoingOn::Rebase {
            branch,
            at: number(at).zip(number(all)),
            // The files tell whether the person is in the middle of it, so this comes after them.
            unsure: None,
            lost: None,
        }
    };
    if has("rebase-merge") {
        return Ok(Some(rebase("rebase-merge", "msgnum", "end")));
    }
    if has("rebase-apply") {
        return Ok(Some(if has("rebase-apply/applying") {
            GoingOn::Patches
        } else {
            rebase("rebase-apply", "next", "last")
        }));
    }
    if has("MERGE_HEAD") {
        return Ok(Some(GoingOn::Merge));
    }
    // With the newer way to keep branches, these two are not files any more.
    // https://git-scm.com/docs/gitrepository-layout
    let is_new = repository.shared().join("reftable").exists();
    for (name, what) in [
        ("CHERRY_PICK_HEAD", GoingOn::CherryPick),
        ("REVERT_HEAD", GoingOn::Revert),
    ] {
        if has(name) || is_new && repository.commit_at(Word::fixed(name), watch)?.is_some() {
            return Ok(Some(what));
        }
    }
    if let Some(steps) = picks(repository) {
        let undoes = steps.first().is_some_and(Step::undoes);
        let (is_open, unsure) = match began(repository, &[], watch)? {
            Began::Done | Began::Past | Began::Lost(_) => (false, None),
            Began::Open(_) => (true, None),
            Began::Unsure(_, step) => (false, Some(step)),
        };
        let left = steps.len().saturating_sub(usize::from(!is_open));
        return Ok(Some(GoingOn::MoreToCome {
            undoes,
            left,
            unsure,
        }));
    }
    Ok(has("BISECT_LOG").then_some(GoingOn::Bisect))
}

/// Where Git goes when the person leaves.
#[derive(Debug)]
pub(crate) struct Before {
    /// The commit, when that is another one than the last.
    pub(crate) to: Option<CommitId>,
    /// Whether Git itself goes there. It does not when `HEAD` moved since its last step.
    pub(crate) by_itself: bool,
}

/// Returns the commit that leaving goes back to.
pub(crate) fn before(
    repository: &Repository,
    going_on: &GoingOn,
    watch: &Watch<'_>,
) -> Result<Before, GitError> {
    let (files, safety): (&[&str], _) = match going_on {
        GoingOn::Merge => (&[], None),
        GoingOn::Rebase { .. } => (&["rebase-merge/orig-head", "rebase-apply/orig-head"], None),
        GoingOn::Patches => (&[], Some("rebase-apply/abort-safety")),
        GoingOn::CherryPick | GoingOn::Revert | GoingOn::MoreToCome { .. } => {
            (&["sequencer/head"], Some("sequencer/abort-safety"))
        }
        // The name of a branch, or a commit.
        GoingOn::Bisect => (&["BISECT_START"], None),
    };
    let read = |name: &str| text(&repository.inside().join(name));
    // This one is no file with the newer way to keep branches.
    let name = match going_on {
        GoingOn::Patches => Some("ORIG_HEAD".to_owned()),
        _ => files.iter().find_map(|name| read(name)),
    };
    let to = match name {
        Some(name) => {
            let name = Foreign::<String>::from(format!("{name}^{{commit}}"));
            repository.commit_at(Word::name(&name)?, watch)?
        }
        None => None,
    };
    let by_itself = match safety.and_then(read) {
        Some(safety) => {
            let safety = CommitId::read(&safety).filter(|safety| !safety.is_nothing());
            safety == repository.last(watch)?
        }
        None => true,
    };
    if files == ["sequencer/head"] && !is_a_beginning(repository, to.as_ref(), watch)? {
        // Git would go to a wrong commit by itself, or say no.
        return Ok(Before {
            to: None,
            by_itself: false,
        });
    }
    Ok(Before { to, by_itself })
}

/// Says whether copying commits can have begun at this one.
///
/// On a branch without commits, Git notes whatever number is in its memory. That can be a commit of another branch.
/// <https://github.com/git/git/blob/v2.56.1/sequencer.c>
fn is_a_beginning(
    repository: &Repository,
    to: Option<&CommitId>,
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let Some(last) = repository.last(watch)? else {
        return Ok(false);
    };
    let Some(to) = to else {
        // A single commit has no such note.
        return Ok(!repository.inside().join("sequencer/head").exists());
    };
    let order = Order::look(&["merge-base"])
        .word(to.word())
        .word(last.word());
    Ok(repository.run(order, watch)?.ended.went_well())
}

/// Reads one short line. Git can remove such a file at any moment.
fn text(file: &Path) -> Option<String> {
    let is_short = fs::metadata(file).is_ok_and(|file| file.is_file() && file.len() < MOST);
    let text = is_short.then(|| fs::read(file).ok())??;
    Some(String::from_utf8_lossy(&text).trim().to_owned())
}
