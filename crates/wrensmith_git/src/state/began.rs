// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;

use wrensmith_process::Word;

use super::file::ChangedFile;
use super::joined::joined_message;
use super::lists::lost_between;
use super::plan::{
    APPLIED, BEGUN, Began, How, Step, commits_since, in_a_rebase, is_there, number, pick, picks,
    steps_in, text, whole,
};
use super::waits::{
    Holds, Way, changed, has_its_message, holds, is_changed_by_git, is_comment, of_apply,
};
use crate::names::{CommitId, RepoPath};
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::Watch;

/// Finds out how far the step came that Git began last.
///
/// Git goes on with the step after it, also when it was killed in the middle or when somebody ran
/// `git reset --hard`. Then a commit would be missing. Making one a second time is as wrong, because it can
/// undo what the person decided. So a step goes on by itself in one case only: the list of Git names it, and
/// `HEAD` stands where the last finished step left it. For the rest the person is asked.
/// <https://github.com/git/git/blob/v2.98.0/sequencer.c>
///
/// `files` are those that differ from the last commit.
pub(crate) fn began(
    repository: &Repository,
    files: &[ChangedFile],
    watch: &Watch<'_>,
) -> Result<Began, GitError> {
    let has = |name: &str| repository.inside().join(name).exists();
    if has("rebase-merge") {
        return in_the_lists(repository, files, watch);
    }
    if has("rebase-apply") {
        return of_apply(repository).map_or(Ok(Began::Done), |commit| {
            in_apply(repository, &commit, files, watch)
        });
    }
    if has("MERGE_HEAD") {
        // Both sides stay in the history, so no commit can get lost.
        return Ok(Began::Done);
    }
    if let Some((commit, way)) = picked(repository, watch)? {
        // Git takes only the index here, and leaves other changed files alone.
        let changed = changed(repository, &[], watch)?;
        if changed.is_empty() {
            // It says itself that nothing is left of it.
            return Ok(Began::Done);
        }
        return with_changes(repository, &commit, way, changed, watch);
    }
    let present = picks(repository).and_then(|steps| steps.into_iter().next());
    present.map_or(Ok(Began::Done), |step| {
        let how = pick(repository, &step, watch)?;
        let changed = changed(repository, &[], watch)?;
        if !matches!(how, How::Done | How::Past)
            && !changed.is_empty()
            && let Some(commit) = whole(repository, &step, watch)?
        {
            let way = if step.undoes() {
                Way::Undone
            } else {
                Way::Copied
            };
            if holds(repository, &commit, way, &changed, watch)? > Holds::Nothing {
                return How::Unsure.with(repository, step, changed.into_iter().collect(), watch);
            }
        }
        how.with(repository, step, Vec::new(), watch)
    })
}

/// Returns the commit that is copied or undone at the moment.
fn picked(repository: &Repository, watch: &Watch<'_>) -> Result<Option<(CommitId, Way)>, GitError> {
    for (name, way) in [
        ("CHERRY_PICK_HEAD", Way::Copied),
        ("REVERT_HEAD", Way::Undone),
    ] {
        if let Some(commit) = repository.commit_at(Word::fixed(name), watch)? {
            return Ok(Some((commit, way)));
        }
    }
    Ok(None)
}

/// Returns the files that differ between the index and the last commit.
pub(crate) fn waits_in_the_index(
    repository: &Repository,
    watch: &Watch<'_>,
) -> Result<BTreeSet<RepoPath>, GitError> {
    changed(repository, &[], watch)
}

/// Says whether a commit of the index and these files has nothing of the commit that is copied or undone.
pub(crate) fn is_beside(
    repository: &Repository,
    files: &[ChangedFile],
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let Some((commit, way)) = picked(repository, watch)? else {
        return Ok(false);
    };
    let changed = changed(repository, files, watch)?;
    Ok(!changed.is_empty() && holds(repository, &commit, way, &changed, watch)? == Holds::Nothing)
}

/// Looks whether these changes are those of a step that Git waits for.
fn with_changes(
    repository: &Repository,
    commit: &CommitId,
    way: Way,
    changed: BTreeSet<RepoPath>,
    watch: &Watch<'_>,
) -> Result<Began, GitError> {
    let holds = holds(repository, commit, way, &changed, watch)?;
    if holds == Holds::Whole {
        return Ok(Began::Done);
    }
    let waiting = changed.into_iter().filter(|_| holds == Holds::Partly);
    How::Unsure.with(repository, Step::of(commit, way), waiting.collect(), watch)
}

/// Finds it out for a rebase with `--apply`, which keeps no list of what it began.
fn in_apply(
    repository: &Repository,
    commit: &CommitId,
    files: &[ChangedFile],
    watch: &Watch<'_>,
) -> Result<Began, GitError> {
    if let Some(since) = number(repository, APPLIED)
        && Some(&since) != repository.last(watch)?.as_ref()
    {
        let found = commits_since(repository, &since, watch)?;
        if is_there(
            repository,
            &Step::of(commit, Way::Copied),
            commit,
            &found,
            watch,
        )? {
            return Ok(Began::Past);
        }
    }
    let changed = changed(repository, files, watch)?;
    with_changes(repository, commit, Way::Copied, changed, watch)
}

/// Finds it out for a rebase that has lists of its steps.
fn in_the_lists(
    repository: &Repository,
    files: &[ChangedFile],
    watch: &Watch<'_>,
) -> Result<Began, GitError> {
    if let Some(lost) = lost_between(repository) {
        return Ok(Began::Lost(lost));
    }
    let begun = steps_in(&text(repository, BEGUN).unwrap_or_default());
    let Some(step) = begun.into_iter().last() else {
        return Ok(Began::Done);
    };
    let changed = changed(repository, files, watch)?;
    let mut waiting = Vec::new();
    if !changed.is_empty() {
        // A command or a name for a place has no changes of its own.
        if step.commit.is_none() && !step.joins_branches() {
            return Ok(Began::Done);
        }
        let holds = in_these(repository, &step, &changed, watch)?;
        if holds == Holds::Whole && (step.joins_branches() || has_its_message(repository)) {
            return Ok(Began::Done);
        }
        if holds > Holds::Nothing {
            waiting.extend(changed);
        }
    }
    let how = in_a_rebase(repository, &step, watch)?;
    how.with(repository, step, waiting, watch)
}

/// Says how much of a step in the list of a rebase is in these changes.
fn in_these(
    repository: &Repository,
    step: &Step,
    changed: &BTreeSet<RepoPath>,
    watch: &Watch<'_>,
) -> Result<Holds, GitError> {
    let (commit, way) = if step.joins_branches() {
        // `git reset` takes this away.
        let other = repository.commit_at(Word::fixed("MERGE_HEAD"), watch)?;
        (other, Way::Joined)
    } else {
        (whole(repository, step, watch)?, Way::Copied)
    };
    commit.map_or(Ok(Holds::Nothing), |commit| {
        holds(repository, &commit, way, changed, watch)
    })
}

/// Says whether the next commit is the one of a step, and not one of the person.
pub(crate) fn step_waits(
    repository: &Repository,
    files: &[ChangedFile],
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let changed = changed(repository, files, watch)?;
    if let Some(commit) = of_apply(repository) {
        return Ok(number(repository, APPLIED) == repository.last(watch)?
            && holds(repository, &commit, Way::Copied, &changed, watch)? == Holds::Whole);
    }
    let begun = steps_in(&text(repository, BEGUN).unwrap_or_default()).pop();
    let has_message =
        begun.is_some_and(|step| step.joins_branches()) || has_its_message(repository);
    Ok(has_message && has_the_step(repository, &changed, watch)?)
}

/// Says whether these changes are the whole step that a rebase began last.
fn has_the_step(
    repository: &Repository,
    changed: &BTreeSet<RepoPath>,
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let step = steps_in(&text(repository, BEGUN).unwrap_or_default()).pop();
    let Some(step) = step.filter(|step| step.commit.is_some() || step.joins_branches()) else {
        return Ok(false);
    };
    Ok(in_these(repository, &step, changed, watch)? == Holds::Whole)
}

/// How a rebase goes on that Git stopped only because it takes a whole message for comments.
pub(crate) enum GoesOn {
    /// The commit is there already, with its message. Git wanted to let the person change it.
    AsItIs,
    /// The last commit needs this message, and what the index has.
    With(Vec<u8>),
}

/// Finds that out. Git had made all steps before by itself, so what the index has can only be of this one.
pub(crate) fn after_an_empty_message(
    repository: &Repository,
    files: &[ChangedFile],
    watch: &Watch<'_>,
) -> Result<Option<GoesOn>, GitError> {
    let step = steps_in(&text(repository, BEGUN).unwrap_or_default()).pop();
    let changed = changed(repository, files, watch)?;
    if step.is_some_and(|step| step.edits_the_message()) {
        let Some(last) = repository.last(watch)?.filter(|_| changed.is_empty()) else {
            return Ok(None);
        };
        return Ok(is_comment(repository, &last, watch)?.then_some(GoesOn::AsItIs));
    }
    if !has_the_step(repository, &changed, watch)? {
        return Ok(None);
    }
    let message = joined_message(repository, files, true, watch)?;
    Ok(message.map(GoesOn::With))
}

/// Returns the commit whose message Git would shorten or refuse when it ends this step of a rebase.
///
/// Git takes each line that begins with `#` for a comment then, and stops when nothing else is there. Without a
/// conflict it keeps both, also a commit that has no message. `joined_message` does this for a step that joins
/// commits.
///
/// `is_certain` means that the person said that the index has the step.
pub(crate) fn keeps_its_message(
    repository: &Repository,
    files: &[ChangedFile],
    is_certain: bool,
    watch: &Watch<'_>,
) -> Result<Option<CommitId>, GitError> {
    let step = steps_in(&text(repository, BEGUN).unwrap_or_default()).pop();
    let Some(step) = step.filter(|step| !step.joins() && !step.joins_branches()) else {
        return Ok(None);
    };
    if asks_for_more(repository) || !is_certain && !step_waits(repository, files, watch)? {
        return Ok(None);
    }
    let Some(commit) = whole(repository, &step, watch)? else {
        return Ok(None);
    };
    Ok(is_changed_by_git(repository, &commit, watch)?.then_some(commit))
}

/// Says whether the commit gets another day, or a key that only the rebase knows of.
pub(super) fn asks_for_more(repository: &Repository) -> bool {
    ["gpg_sign_opt", "ignore_date", "cdate_is_adate"]
        .iter()
        .any(|name| text(repository, &format!("rebase-merge/{name}")).is_some())
}
