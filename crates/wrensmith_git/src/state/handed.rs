// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Steps of a rebase that a person solved and that the app gave to Git to end.
//!
//! Another program can run `git reset --hard` or `git stash` right after the last look of the app. Git goes on
//! without the step then, says nothing, and notes the step as done. So the app writes down what the commit has to
//! hold, before Git goes on. The end is held against that. The file lies in the folder of the rebase, and Git
//! deletes it with that.

use std::collections::BTreeSet;

use wrensmith_process::Word;
use wrensmith_project::{Access, Foreign, save};

use super::plan::text;
use super::waits::changed;
use crate::names::CommitId;
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// The name of our list in the folder of the rebase.
const LIST: &str = "wrensmith-steps";

/// A solved step.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Handed {
    commit: CommitId,
    /// All files that the commit has to have.
    tree: CommitId,
    /// Where `HEAD` stood.
    head: CommitId,
    /// How often `HEAD` had come there by then. A rebase can go back to a place.
    visit: usize,
}

impl Handed {
    fn read(line: &str) -> Option<Self> {
        let mut words = line.split(' ');
        let mut id = || CommitId::read(words.next()?);
        let (commit, tree, head) = (id()?, id()?, id()?);
        Some(Self {
            commit,
            tree,
            head,
            visit: words.next()?.parse().ok()?,
        })
    }

    fn line(&self) -> String {
        format!(
            "{} {} {} {}\n",
            self.commit, self.tree, self.head, self.visit
        )
    }
}

/// Writes down that Git ends the present step now, and returns all that were written down in this rebase.
///
/// `ends` says whether it does. Git can also pass over the step.
pub(crate) fn hand_over(
    repository: &Repository,
    present: Option<&CommitId>,
    ends: bool,
    watch: &Watch<'_>,
) -> Result<Vec<Handed>, GitError> {
    let folders = ["rebase-merge", "rebase-apply"].into_iter();
    let mut folders = folders.filter(|folder| repository.inside().join(folder).exists());
    let Some(list) = folders.next().map(|folder| format!("{folder}/{LIST}")) else {
        return Ok(Vec::new());
    };
    let before = text(repository, &list).unwrap_or_default();
    let mut handed: Vec<Handed> = before.lines().filter_map(Handed::read).collect();
    // Git is still in this step, so an earlier try did not end it.
    handed.retain(|step| Some(&step.commit) != present);
    if let Some(commit) = present.filter(|_| ends) {
        handed.extend(waiting(repository, commit, watch)?);
    }
    let now: String = handed.iter().map(Handed::line).collect();
    if now != before {
        let file = repository.inside().join(&list);
        save(&file, now.as_bytes(), Access::LikeOtherFiles)?;
    }
    Ok(handed)
}

/// Returns what the commit of the present step has to hold, or nothing when no change waits for it.
fn waiting(
    repository: &Repository,
    commit: &CommitId,
    watch: &Watch<'_>,
) -> Result<Option<Handed>, GitError> {
    let Some(head) = repository.last(watch)? else {
        return Ok(None);
    };
    if changed(repository, &[], watch)?.is_empty() {
        return Ok(None);
    }
    let done = repository.run(Order::work(&["write-tree"]), watch)?;
    // Git makes none while a file has a conflict, and then it does not go on either.
    let tree = String::from_utf8_lossy(&done.output);
    let tree = CommitId::read(tree.trim()).filter(|_| done.ended.went_well());
    let visit = repository.visits(&head, watch)?;
    Ok(tree.map(|tree| Handed {
        commit: commit.clone(),
        tree,
        head,
        visit,
    }))
}

/// Returns the steps that Git made no commit of, after the rebase is over.
///
/// The log of `HEAD` has each commit, also one that was changed or left since. Without a log only the history is
/// there, and then a step can be named that went into another commit.
pub(crate) fn not_made(
    repository: &Repository,
    handed: &[Handed],
    watch: &Watch<'_>,
) -> Result<Vec<CommitId>, GitError> {
    let mut missing = Vec::new();
    for step in handed {
        let since = repository.heads_since(&step.head, step.visit, watch)?;
        let since: Vec<String> = since
            .iter()
            .map(|commit| format!("{commit}^{{tree}}\n"))
            .collect();
        // A commit that is gone by now only gets another line.
        let order = Order::look(&["cat-file", "--batch-check=%(objectname)"]);
        let mut trees = trees(&repository.ask(order.input(since.concat().into_bytes()), watch)?);
        if !trees.contains(&step.tree) {
            let range = Foreign::<String>::from(format!("{}..HEAD", step.head));
            let order = Order::look(&["log", "--no-show-signature", "--format=%T"]);
            trees = self::trees(&repository.ask(order.word(Word::name(&range)?), watch)?);
        }
        if !trees.contains(&step.tree) {
            missing.push(step.commit.clone());
        }
    }
    Ok(missing)
}

fn trees(answer: &[u8]) -> BTreeSet<CommitId> {
    let answer = String::from_utf8_lossy(answer);
    answer.lines().filter_map(CommitId::read).collect()
}
