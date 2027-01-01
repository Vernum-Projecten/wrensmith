// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The lists of a rebase, held against each other. No commit may get lost between them without a word.
//!
//! Git takes a step out of `git-rebase-todo` first and adds it to `done` after that. When it is killed in
//! between, the step stands in neither, and `git rebase --continue` passes over it without a word. The number
//! in `end` tells it, because Git writes it from both lists whenever it goes on.
//! <https://github.com/git/git/blob/v2.98.0/sequencer.c>

use std::collections::{BTreeMap, BTreeSet};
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

/// Since this version Git leaves the empty lines out of [`ALL`]. Before it, they are in the first number, which
/// stays until somebody goes on. <https://github.com/git/git/blob/v2.40.0/sequencer.c>
const COUNTS_ONLY_STEPS: (u32, u32) = (2, 41);

/// Steps of a rebase that stand in no list of Git any more.
///
/// Git was ended between its two lists, or another program took a line out. Git goes on without them and says
/// nothing. The app never makes one by itself, because it cannot know what the person wrote there. Show both
/// lists, and offer [`Repository::leave`], which brings everything back from before, or
/// [`Repository::go_on_without`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct LostSteps {
    /// How many are missing.
    pub count: usize,
    /// The number of the first one, when Git was ended there. The first step of the list is 1.
    pub at: usize,
    /// The line that stood in that place when the rebase began. The person can have changed it in the
    /// editor, and Git does not say that. Without a line nobody can know which step it was.
    pub stood_there: Option<Foreign<String>>,
    /// The lines that Git began with, in their order.
    pub begun: Vec<Foreign<String>>,
    /// The lines that still come.
    pub coming: Vec<Foreign<String>>,
}

/// Counts the lists of Git, and says when a step is in none of them.
pub(super) fn lost_between(repository: &Repository) -> Option<LostSteps> {
    // Without the number, Git began with nothing yet.
    let all: usize = text(repository, ALL)?.trim().parse().ok()?;
    let list = |name: &str| steps_in(&text(repository, name).unwrap_or_default());
    let (begun, coming, before) = (list(BEGUN), list(REBASE), list(BEFORE_THE_EDIT));
    let when = |name: &str| -> Option<SystemTime> {
        let file = repository.inside().join(name);
        file.metadata().and_then(|file| file.modified()).ok()
    };
    // The number is from before an edit with `--edit-todo`, so the list from before it has to fit.
    let was_edited = when(BEFORE_THE_EDIT) > when(ALL);
    let then = if was_edited { &before } else { &coming };
    let mut count = all.checked_sub(begun.len().checked_add(then.len())?)?;
    if repository.runner().is_older_than(COUNTS_ONLY_STEPS) {
        let list = if was_edited { BEFORE_THE_EDIT } else { REBASE };
        let lists = [BEGUN, list].map(|name| text(repository, name).unwrap_or_default());
        let lines = lists.iter().flat_map(|list| list.lines());
        let empty = lines.filter(|line| line.trim().is_empty()).count();
        // With as many lost steps as empty lines nobody can tell. Then the end names their commits.
        count = count.checked_sub(empty).unwrap_or(count);
    }
    if count == 0 {
        return None;
    }
    // Everything around the gap has to be the same, line by line.
    let (first, rest) = before
        .split_at_checked(begun.len())
        .unwrap_or((&before, &[]));
    let behind = rest.get(count..).unwrap_or_default();
    let is_same = |one: &[Step], other: &[Step]| {
        one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.is_same(other))
    };
    let fits = count == 1 && is_same(first, &begun) && is_same(behind, &coming);
    let lines = |steps: &[Step]| steps.iter().map(|step| step.line.clone().into()).collect();
    Some(LostSteps {
        count,
        at: begun.len().saturating_add(1),
        stood_there: rest
            .first()
            .filter(|_| fits)
            .map(|step| step.line.clone().into()),
        begun: lines(&begun),
        coming: lines(&coming),
    })
}

/// What has to be there at the end of a rebase.
#[derive(Debug, Default)]
pub(crate) struct Expected {
    /// Each commit that the branch had, and the one that the end has to lead to. Nothing stands for a commit
    /// that Git makes when it goes on.
    pub(crate) commits: BTreeMap<CommitId, Option<CommitId>>,
    /// The commits that a list says to leave out, with `drop`.
    pub(crate) dropped: BTreeSet<CommitId>,
    /// The commits that a list names. The others can be from before the place where the rebase began.
    pub(crate) listed: BTreeSet<CommitId>,
    /// The commits that join two branches and that Git makes when it goes on. It makes none, and says nothing,
    /// when the other branch is in the history already.
    pub(crate) joining: BTreeSet<CommitId>,
    /// The place where the rebase began.
    pub(crate) onto: Option<CommitId>,
    /// Whether the copies have the days of their authors, which `--reset-author-date` changes.
    pub(crate) keeps_days: bool,
}

impl Expected {
    /// Reads it before Git goes on, because Git deletes its lists at the end.
    ///
    /// `passes_over` says that nothing comes of the present step.
    pub(crate) fn read(
        repository: &Repository,
        passes_over: bool,
        watch: &Watch<'_>,
    ) -> Result<Self, GitError> {
        if repository.inside().join("rebase-apply").exists() {
            return Self::of_apply(repository, passes_over, watch);
        }
        let list = |name: &str| steps_in(&text(repository, name).unwrap_or_default());
        let (begun, coming, before) = (list(BEGUN), list(REBASE), list(BEFORE_THE_EDIT));
        let every = || begun.iter().chain(&coming);
        // Without these, a branch gets flat, and nothing stands for a joining commit.
        let keeps_branches =
            |step: &Step| step.joins_branches() || step.goes_elsewhere() || step.names_a_place();
        let has_joins = every().chain(&before).any(keeps_branches);
        let old = old_commits(repository, has_joins, watch)?;
        if old.is_empty() {
            return Ok(Self::default());
        }
        let present = begun.last().filter(|_| !passes_over);
        let comes = coming.iter().chain(present).filter(|step| !step.drops());
        let mut comes = commits_of(repository, comes, watch)?;
        let pending = text(repository, PENDING).unwrap_or_default();
        comes.extend(pending.lines().filter_map(CommitId::read));
        let joined = commits_of(repository, begun.iter().filter(|step| step.joins()), watch)?;
        let copies = copies(repository, &begun, &joined);
        // The next commit is put into the last one then, and that gets another number.
        let next = coming
            .iter()
            .find(|step| step.commit.is_some() && !step.drops());
        let changes_last = present.into_iter().chain(next).any(Step::joins);
        let newest = repository.last(watch)?.filter(|_| changes_last);
        let dropped = commits_of(repository, every().filter(|step| step.drops()), watch)?;
        let mut listed = commits_of(repository, every().chain(&before), watch)?;
        listed.extend(copies.keys().cloned());
        let joining = every().filter(|step| step.joins_branches() && !step.drops());
        let mut joining = commits_of(repository, joining, watch)?;
        let commits = old.into_iter().map(|commit| {
            let copy = match copies.get(&commit) {
                Some(copy) => Some(copy.clone()),
                None if comes.contains(&commit) => None,
                // It stays as it is, or it is gone.
                None => Some(commit.clone()),
            };
            (commit, copy.filter(|copy| newest.as_ref() != Some(copy)))
        });
        let commits: BTreeMap<_, _> = commits.collect();
        joining.retain(|commit| matches!(commits.get(commit), Some(None)));
        Ok(Self {
            commits,
            dropped,
            listed,
            joining,
            onto: number(repository, "rebase-merge/onto"),
            keeps_days: text(repository, "rebase-merge/ignore_date").is_none(),
        })
    }
}

impl Expected {
    /// Reads it for a rebase with `--apply`. It copies commits only, and has a numbered patch of each.
    fn of_apply(
        repository: &Repository,
        passes_over: bool,
        watch: &Watch<'_>,
    ) -> Result<Self, GitError> {
        let count = |name: &str| -> usize {
            let count = text(repository, &format!("rebase-apply/{name}"));
            count
                .and_then(|count| count.trim().parse().ok())
                .unwrap_or_default()
        };
        let from = count("next").saturating_add(usize::from(passes_over));
        let coming = (from..=count("last")).filter_map(|number| {
            let patch = text(repository, &format!("rebase-apply/{number:04}"))?;
            CommitId::read(patch.strip_prefix("From ")?.split(' ').next()?)
        });
        let coming: BTreeSet<CommitId> = coming.collect();
        let made = text(repository, "rebase-apply/rewritten").unwrap_or_default();
        let made = made.lines().filter_map(|line| line.split_once(' '));
        let made = made.filter_map(|(old, new)| CommitId::read(old).zip(CommitId::read(new)));
        let copies: BTreeMap<CommitId, CommitId> = made.collect();
        let old = old_commits(repository, false, watch)?;
        let commits = old.into_iter().map(|commit| {
            let copy = match copies.get(&commit) {
                Some(copy) => Some(copy.clone()),
                None if coming.contains(&commit) => None,
                None => Some(commit.clone()),
            };
            (commit, copy)
        });
        Ok(Self {
            commits: commits.collect(),
            listed: coming.iter().chain(copies.keys()).cloned().collect(),
            onto: number(repository, "rebase-apply/onto"),
            keeps_days: true,
            ..Self::default()
        })
    }
}

/// Reads which commit Git made of which one.
fn copies(
    repository: &Repository,
    begun: &[Step],
    joined: &BTreeSet<CommitId>,
) -> BTreeMap<CommitId, CommitId> {
    // Git notes a commit also when nothing came of it. Then the branch stayed where it was.
    let mut stood = number(repository, "rebase-merge/onto");
    let mut copies: BTreeMap<CommitId, CommitId> = BTreeMap::new();
    for line in text(repository, MADE).unwrap_or_default().lines() {
        let pair = line.split_once(' ');
        let pair = pair.and_then(|(old, new)| CommitId::read(old).zip(CommitId::read(new)));
        let Some((old, new)) = pair else {
            continue;
        };
        // Commits in their right place stay as they are, and Git notes nothing of them.
        let is_another = old != new && begun.iter().any(|step| step.commit.as_ref() == Some(&new));
        if joined.contains(&old) && !comes_after_a_reset(begun, &old) {
            // It went into the last commit, which has another number since then.
            for copy in copies.values_mut() {
                if stood.as_ref() == Some(copy) {
                    *copy = new.clone();
                }
            }
        }
        if joined.contains(&old) || !(is_another || stood.as_ref() == Some(&new)) {
            copies.insert(old, new.clone());
        }
        stood = Some(new);
    }
    copies
}

/// Says whether the branch went to another place right before this commit.
fn comes_after_a_reset(begun: &[Step], commit: &CommitId) -> bool {
    let at = begun
        .iter()
        .position(|step| step.commit.as_ref() == Some(commit));
    let before = begun.iter().take(at.unwrap_or_default()).rev();
    let mut between = before.take_while(|step| step.commit.is_none());
    between.any(Step::goes_elsewhere)
}

/// Lists the commits that the branch had and the new place has not.
fn old_commits(
    repository: &Repository,
    has_joins: bool,
    watch: &Watch<'_>,
) -> Result<Vec<CommitId>, GitError> {
    let has_lists = repository.inside().join("rebase-merge").exists();
    let folder = if has_lists {
        "rebase-merge"
    } else {
        "rebase-apply"
    };
    let [Some(onto), Some(old)] =
        ["onto", "orig-head"].map(|name| number(repository, &format!("{folder}/{name}")))
    else {
        return Ok(Vec::new());
    };
    let mut order = Order::look(&["rev-list", "--right-only", "--cherry-pick"]);
    if !has_joins {
        order = order.fixed("--no-merges");
    }
    let both = Foreign::<String>::from(format!("{onto}...{old}"));
    // With `ignore = all` in the project, Git takes two commits for the same one when they only give a submodule
    // another version. It leaves ours out of the rebase then, and it has to be named.
    let order = order.word(Word::name(&both)?);
    let answer = repository.run_on_files(order, None, watch)?.well()?;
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
