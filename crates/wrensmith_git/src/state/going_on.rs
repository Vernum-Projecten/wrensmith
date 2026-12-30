// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::path::Path;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use crate::names::{BranchName, CommitId};
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::Watch;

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
    },
    /// Patches from an e-mail are added, with `git am` in a terminal.
    Patches,
    /// A commit of another branch is copied. A commit ends it.
    CherryPick,
    /// A commit is undone with a new one. A commit ends it.
    Revert,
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
    Ok(has("BISECT_LOG").then_some(GoingOn::Bisect))
}

/// Returns the commit that leaving goes back to, when that is another one than the last.
pub(crate) fn before(
    repository: &Repository,
    going_on: &GoingOn,
    watch: &Watch<'_>,
) -> Result<Option<CommitId>, GitError> {
    let files: &[&str] = match going_on {
        GoingOn::Merge => &[],
        GoingOn::Rebase { .. } => &["rebase-merge/orig-head", "rebase-apply/orig-head"],
        GoingOn::Patches => return repository.commit_at(Word::fixed("ORIG_HEAD^{commit}"), watch),
        GoingOn::CherryPick | GoingOn::Revert => &["sequencer/head"],
        // The name of a branch, or a commit.
        GoingOn::Bisect => &["BISECT_START"],
    };
    let mut names = files
        .iter()
        .filter_map(|name| text(&repository.inside().join(name)));
    names.next().map_or(Ok(None), |name| {
        let name = Foreign::<String>::from(format!("{name}^{{commit}}"));
        repository.commit_at(Word::name(&name)?, watch)
    })
}

/// Reads one short line. Git can remove such a file at any moment.
fn text(file: &Path) -> Option<String> {
    let is_short = fs::metadata(file).is_ok_and(|file| file.is_file() && file.len() < MOST);
    let text = is_short.then(|| fs::read(file).ok())??;
    Some(String::from_utf8_lossy(&text).trim().to_owned())
}
