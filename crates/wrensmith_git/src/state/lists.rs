// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lists of a rebase, held against each other. No commit may get lost between them.
//!
//! Git takes a step out of `git-rebase-todo` first and adds it to `done` after that. When it is killed in
//! between, the step stands in neither, and `git rebase --continue` passes over it without a word. The number
//! in `end` tells it, because Git writes it from both lists whenever it goes on.
//! <https://github.com/git/git/blob/v2.98.0/sequencer.c>

use std::collections::BTreeSet;
use std::time::SystemTime;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::plan::{BEGUN, MADE, REBASE, Step, number, steps_in, text, whole};
use crate::names::CommitId;
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// How many steps there are. Git writes it when it begins and when it goes on.
const ALL: &str = "rebase-merge/end";
/// The list as it was before somebody edited it last, which is the whole one when nobody did.
const BEFORE_THE_EDIT: &str = "rebase-merge/git-rebase-todo.backup";
/// Commits that Git is done with and has not noted in [`MADE`], because more are joined with them.
const PENDING: &str = "rebase-merge/rewritten-pending";

/// A step that stands in no list of Git.
pub(super) struct Lost {
    pub(super) step: Step,
    /// Whether it is certain that it is this one. Then Git did nothing of it yet.
    pub(super) is_certain: bool,
}

/// Finds the step that Git was at when it was killed between its two lists.
///
/// When only the number shows that something is missing, and somebody edited the list, the first commit of the
/// old branch that no list names stands for it.
pub(super) fn lost_between(
    repository: &Repository,
    watch: &Watch<'_>,
) -> Result<Option<Lost>, GitError> {
    let Some(all) = text(repository, ALL).and_then(|all| all.trim().parse::<usize>().ok()) else {
        // Git began with nothing yet.
        return Ok(None);
    };
    let list = |name: &str| steps_in(&text(repository, name).unwrap_or_default());
    let (done, coming, before) = (list(BEGUN), list(REBASE), list(BEFORE_THE_EDIT));
    let when = |name: &str| -> Option<SystemTime> {
        let file = repository.inside().join(name);
        file.metadata().and_then(|file| file.modified()).ok()
    };
    // The number is from before such an edit, so the list from before it has to fit.
    let was_edited = when(BEFORE_THE_EDIT) > when(ALL);
    let then = if was_edited { &before } else { &coming };
    let known = done.len().saturating_add(then.len());
    if known >= all {
        return Ok(None);
    }
    if !was_edited {
        let mut missing = before.clone();
        for step in done.iter().chain(&coming) {
            if let Some(at) = missing.iter().position(|other| other.is_same(step)) {
                missing.remove(at);
            }
        }
        // Git takes the steps in their order, so it stood right before the next one.
        let next = coming.first();
        let at = next.map_or(Some(before.len()), |next| {
            before.iter().position(|step| step.is_same(next))
        });
        let right_before = at.and_then(|at| before.get(at.checked_sub(1)?));
        let step = right_before.filter(|step| missing.contains(step));
        if let Some(step) = step {
            return Ok(Some(Lost {
                step: step.clone(),
                is_certain: missing.len() == 1 && known.saturating_add(1) == all,
            }));
        }
    }
    let named = commits_of(repository, done.iter().chain(&coming), watch)?;
    let old = old_commits(repository, watch)?;
    let step = old
        .into_iter()
        .find(|commit| !named.contains(commit))
        .map(|commit| Step::copy_of(&commit));
    Ok(step.map(|step| Lost {
        step,
        is_certain: false,
    }))
}

/// Returns the commits of the old branch that would have no copy when Git goes on to the end.
///
/// `passes_over` says that nothing comes of the present step.
pub(crate) fn without_a_copy(
    repository: &Repository,
    passes_over: bool,
    watch: &Watch<'_>,
) -> Result<BTreeSet<CommitId>, GitError> {
    let mut without: BTreeSet<CommitId> = old_commits(repository, watch)?.into_iter().collect();
    if without.is_empty() {
        return Ok(without);
    }
    let list = |name: &str| steps_in(&text(repository, name).unwrap_or_default());
    let (done, mut coming) = (list(BEGUN), list(REBASE));
    let joined = done.iter().filter(|step| step.joins());
    let joined = commits_of(repository, joined, watch)?;
    // The person does not want these.
    coming.extend(done.iter().filter(|step| step.drops()).cloned());
    if !passes_over {
        coming.extend(done.last().cloned());
    }
    for commit in commits_of(repository, coming.iter(), watch)? {
        without.remove(&commit);
    }
    for commit in text(repository, PENDING).unwrap_or_default().lines() {
        without.retain(|other| other.as_str() != commit);
    }
    // Git notes a commit also when nothing came of it. Then the branch stayed where it was.
    let mut stood = number(repository, "rebase-merge/onto").map(|onto| onto.to_string());
    for line in text(repository, MADE).unwrap_or_default().lines() {
        let Some((old, new)) = line.split_once(' ') else {
            continue;
        };
        let is_joined = joined.iter().any(|joined| joined.as_str() == old);
        // Commits in their right place stay as they are, and Git notes nothing of them.
        let is_another = |step: &Step| step.commit.as_ref().is_some_and(|at| at.as_str() == new);
        let is_nothing = stood.as_deref() == Some(new) || old != new && done.iter().any(is_another);
        if is_joined || !is_nothing {
            without.retain(|other| other.as_str() != old);
        }
        stood = Some(new.to_owned());
    }
    Ok(without)
}

/// Lists the commits that the branch had and the new place has not, the oldest one first.
fn old_commits(repository: &Repository, watch: &Watch<'_>) -> Result<Vec<CommitId>, GitError> {
    let [Some(onto), Some(old)] =
        ["onto", "orig-head"].map(|name| number(repository, &format!("rebase-merge/{name}")))
    else {
        return Ok(Vec::new());
    };
    let order = Order::look(&["rev-list", "--reverse", "--no-merges", "--right-only"]);
    let both = Foreign::<String>::from(format!("{onto}...{old}"));
    let order = order.fixed("--cherry-pick").word(Word::name(&both)?);
    let answer = repository.ask(order.fixed("--not").fixed("HEAD"), watch)?;
    let answer = String::from_utf8_lossy(&answer);
    Ok(answer.lines().filter_map(CommitId::read).collect())
}

fn commits_of<'a>(
    repository: &Repository,
    steps: impl Iterator<Item = &'a Step>,
    watch: &Watch<'_>,
) -> Result<BTreeSet<CommitId>, GitError> {
    let mut commits = BTreeSet::new();
    for step in steps {
        // Git writes whole numbers into these lists. Only a person writes short ones.
        let commit = step.commit.as_ref();
        match commit.and_then(|commit| CommitId::read(commit.as_str())) {
            Some(commit) => commits.extend([commit]),
            None => commits.extend(whole(repository, step, watch)?),
        }
    }
    Ok(commits)
}
