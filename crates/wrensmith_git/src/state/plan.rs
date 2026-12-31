// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::file::ChangedFile;
use super::lists::{LostSteps, lost_between};
use super::waits::{Holds, Way, changed, has_its_message, holds, loses_a_line, of_apply};
use crate::commit::commits_of_the_app;
use crate::names::{CommitId, RepoPath};
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, SUBMODULES_TOO, Watch};
use crate::throwing::NamedCommit;

/// The list of commits that are copied or undone, with the present one first.
const PICKS: &str = "sequencer/todo";
/// The list of a rebase, without the present one.
pub(super) const REBASE: &str = "rebase-merge/git-rebase-todo";
/// What a rebase began with, the present one last.
pub(super) const BEGUN: &str = "rebase-merge/done";
/// Each commit that a rebase is done with, and the one that it made of it.
pub(super) const MADE: &str = "rebase-merge/rewritten-list";
/// It is there when a rebase stopped in a commit by itself.
const STOPPED: &str = "rebase-merge/stopped-sha";
/// It is there when the commit was made, and the rebase stopped for the person to change it. At a conflict of a
/// step that joins commits Git writes it too, before anything of that step is in a commit.
const TO_CHANGE: &str = "rebase-merge/amend";
/// The last commit that Git knows of in a rebase with `--apply`.
const APPLIED: &str = "rebase-apply/abort-safety";
/// Every command of these lists. <https://git-scm.com/docs/git-rebase#INTERACTIVE_MODE>
const COMMANDS: [&str; 26] = [
    "pick",
    "p",
    "revert",
    "edit",
    "e",
    "reword",
    "r",
    "fixup",
    "f",
    "squash",
    "s",
    "exec",
    "x",
    "break",
    "b",
    "label",
    "l",
    "reset",
    "t",
    "merge",
    "m",
    "update-ref",
    "u",
    "noop",
    "drop",
    "d",
];
/// Nobody makes more commits than this between two steps.
const MOST: &str = "--max-count=1000";

/// A line in a list of Git, such as `pick 7c49aba Title`, `merge -C 7c49aba name # Title` or `label name`.
///
/// <https://git-scm.com/docs/git-rebase#INTERACTIVE_MODE>
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Step {
    /// The whole line.
    pub(crate) line: String,
    what: String,
    /// The commit that it is about. Its number can be a short one.
    pub(crate) commit: Option<CommitId>,
}

impl Step {
    fn read(line: &str) -> Option<Self> {
        // Git reads tabs and spaces before and between the words too.
        let words: Vec<&str> = line.split_whitespace().collect();
        let (what, behind) = words.split_first()?;
        // A setting can give a comment another sign than `#`.
        if !COMMANDS.contains(what) {
            return None;
        }
        // What stands behind `merge` or `label` without a number of its own is a name.
        let has_commit = match *what {
            "merge" | "m" => behind.first().is_some_and(|word| word.starts_with('-')),
            "label" | "l" | "reset" | "t" | "exec" | "x" | "break" | "b" | "update-ref" | "u"
            | "noop" => false,
            _ => true,
        };
        let mut numbers = behind.iter().filter(|word| !word.starts_with('-'));
        let number = numbers.next().filter(|_| has_commit);
        Some(Self {
            line: line.to_owned(),
            what: (*what).to_owned(),
            commit: number.and_then(|number| CommitId::read_short(number)),
        })
    }

    /// Returns a step that stands in no list.
    fn of(commit: &CommitId, way: Way) -> Self {
        let what = if way == Way::Undone { "revert" } else { "pick" };
        Self {
            line: format!("{what} {commit}"),
            what: what.to_owned(),
            commit: Some(commit.clone()),
        }
    }

    /// Says whether two lists mean the same step. One can have the short number and the title of a commit.
    pub(super) fn is_same(&self, other: &Self) -> bool {
        match (&self.commit, &other.commit) {
            (Some(one), Some(other)) => {
                one.as_str().starts_with(other.as_str()) || other.as_str().starts_with(one.as_str())
            }
            (None, None) => self.line == other.line,
            _ => false,
        }
    }

    /// Says whether the commit becomes one with the one before it.
    pub(super) fn joins(&self) -> bool {
        matches!(self.what.as_str(), "fixup" | "f" | "squash" | "s")
    }

    /// Says whether the person writes another message in it.
    fn edits_the_message(&self) -> bool {
        matches!(self.what.as_str(), "reword" | "r")
    }

    /// Says whether it joins two branches.
    pub(super) fn joins_branches(&self) -> bool {
        matches!(self.what.as_str(), "merge" | "m")
    }

    /// Says whether the branch goes to another place.
    pub(super) fn goes_elsewhere(&self) -> bool {
        matches!(self.what.as_str(), "reset" | "t")
    }

    /// Says whether it gives a place a name, for a branch that is joined later.
    pub(super) fn names_a_place(&self) -> bool {
        matches!(self.what.as_str(), "label" | "l")
    }

    /// Says whether the person left the commit out.
    pub(super) fn drops(&self) -> bool {
        matches!(self.what.as_str(), "drop" | "d")
    }

    fn does(&self) -> StepDoes {
        match self.what.as_str() {
            "revert" => StepDoes::Undoes,
            _ if self.joins_branches() => StepDoes::JoinsBranches,
            _ if self.joins() => StepDoes::JoinsCommits,
            _ => StepDoes::Copies,
        }
    }

    /// Says whether the commit is undone. Otherwise it is copied.
    pub(crate) fn undoes(&self) -> bool {
        self.what == "revert"
    }
}

/// A step that Git began, and nothing tells for certain whether it is done.
///
/// Ask the person whether the history has it already, with [`OpenStep::title`]. The answer goes to
/// [`Repository::go_on_after`].
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct OpenStep {
    /// What the step does with the commit.
    pub does: StepDoes,
    /// The commit that is copied, undone or moved. Joining two branches in a rebase can have none.
    pub commit: Option<CommitId>,
    /// The first line of its message, or the line in the list of Git.
    pub title: Foreign<String>,
    /// The files that the commit changed.
    pub files: Vec<RepoPath>,
    /// The commits since Git was certainly not there yet, the newest one first. When the step is done, it is
    /// one of these.
    pub since: Vec<NamedCommit>,
    /// Changes that wait in files of the step. With [`StepIs::Done`](crate::StepIs::Done) Git makes the commit
    /// of the step from everything in the index, with its author and message. Show them.
    pub waiting: Vec<RepoPath>,
}

/// What a step does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum StepDoes {
    /// It makes a commit once more, in another place. A rebase moves commits so.
    Copies,
    /// It makes a commit that takes another one back.
    Undoes,
    /// It puts the changes of a commit into the one before it.
    JoinsCommits,
    /// It joins two branches.
    JoinsBranches,
}

/// How far the step came that Git began last.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Began {
    /// Git ends it with what waits for a commit, or it was no step with changes.
    Done,
    /// The history has it already, so nothing that waits belongs to it.
    Past,
    /// It is certainly not done.
    Open(Step),
    /// Only the person can say it.
    Unsure(Step, OpenStep),
    /// There was another one, and no list of Git has it any more.
    Lost(LostSteps),
}

pub(super) fn steps_in(list: &str) -> Vec<Step> {
    list.lines().filter_map(Step::read).collect()
}

/// Reads a file of Git, or nothing when it is not there.
pub(super) fn text(repository: &Repository, name: &str) -> Option<String> {
    let text = fs::read(repository.inside().join(name)).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// Reads a file of Git with one number in it.
pub(super) fn number(repository: &Repository, name: &str) -> Option<CommitId> {
    let number = text(repository, name).and_then(|text| CommitId::read(text.trim()));
    number.filter(|number| !number.is_nothing())
}

/// Returns the commits that are copied or undone, with the present one first.
pub(super) fn picks(repository: &Repository) -> Option<Vec<Step>> {
    let list = text(repository, PICKS)?;
    let steps = steps_in(&list).into_iter();
    Some(steps.filter(|step| step.commit.is_some()).collect())
}

/// Returns the commits that Git still makes when the person goes on.
pub(crate) fn still_to_come(repository: &Repository) -> Vec<CommitId> {
    let lists = [PICKS, REBASE].into_iter();
    let lists = lists.filter_map(|list| text(repository, list));
    lists
        .flat_map(|list| steps_in(&list))
        .filter_map(|step| step.commit)
        .collect()
}

/// Returns the commit of the present step.
pub(crate) fn present(
    repository: &Repository,
    watch: &Watch<'_>,
) -> Result<Option<CommitId>, GitError> {
    if let Some(commit) = of_apply(repository) {
        return Ok(Some(commit));
    }
    let step = match picks(repository) {
        Some(steps) => steps.into_iter().next(),
        None => steps_in(&text(repository, BEGUN).unwrap_or_default()).pop(),
    };
    if let Some(step) = step {
        return whole(repository, &step, watch);
    }
    // A single commit has no list.
    for name in ["CHERRY_PICK_HEAD", "REVERT_HEAD"] {
        let commit = repository.commit_at(Word::fixed(name), watch)?;
        if commit.is_some() {
            return Ok(commit);
        }
    }
    Ok(None)
}

/// Returns a rebase list that begins with this step again.
///
/// A step that joins commits left half a message when it stopped, and Git would go on with that one. It would lose
/// the message of a commit that came since, and Git 2.34 writes a wrong one. Git throws the half one away when the
/// next step joins nothing, and only `noop` does not count for that.
/// <https://github.com/git/git/blob/v2.54.0/sequencer.c>
pub(crate) fn rebase_list_with(repository: &Repository, step: &Step) -> String {
    let rest = text(repository, REBASE).unwrap_or_default();
    let before = if step.joins() { "exec true\n" } else { "" };
    format!("{before}{}\n{rest}", step.line)
}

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
    let step = steps_in(&text(repository, BEGUN).unwrap_or_default()).pop();
    let Some(step) = step.filter(|step| step.commit.is_some() || step.joins_branches()) else {
        return Ok(false);
    };
    Ok((step.joins_branches() || has_its_message(repository))
        && in_these(repository, &step, &changed, watch)? == Holds::Whole)
}

/// Returns the commit whose message Git would shorten when it ends this step of a rebase.
///
/// Git takes each line that begins with `#` for a comment then, and stops when nothing else is there. A step
/// that joins commits has real comments, so this is for the others only.
pub(crate) fn keeps_its_message(
    repository: &Repository,
    files: &[ChangedFile],
    watch: &Watch<'_>,
) -> Result<Option<CommitId>, GitError> {
    let step = steps_in(&text(repository, BEGUN).unwrap_or_default()).pop();
    let Some(step) = step.filter(|step| !step.joins() && !step.joins_branches()) else {
        return Ok(None);
    };
    // With these, the commit gets another day or a key that only the rebase knows of.
    let has_more = ["gpg_sign_opt", "ignore_date", "cdate_is_adate"]
        .iter()
        .any(|name| text(repository, &format!("rebase-merge/{name}")).is_some());
    if has_more || !step_waits(repository, files, watch)? {
        return Ok(None);
    }
    let Some(commit) = whole(repository, &step, watch)? else {
        return Ok(None);
    };
    Ok(loses_a_line(repository, &commit, watch)?.then_some(commit))
}

/// What is known about a step.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum How {
    Done,
    /// It is, and what waits is something else.
    Past,
    Open,
    Unsure,
}

impl How {
    fn with(
        self,
        repository: &Repository,
        step: Step,
        waiting: Vec<RepoPath>,
        watch: &Watch<'_>,
    ) -> Result<Began, GitError> {
        Ok(match self {
            Self::Done => Began::Done,
            Self::Past => Began::Past,
            Self::Open => Began::Open(step),
            Self::Unsure => {
                let whole = whole(repository, &step, watch)?;
                let about = match &whole {
                    Some(whole) => about_one(repository, whole, watch)?,
                    None => None,
                };
                let title = about.and_then(|about| about.message.lines().next().map(str::to_owned));
                let open = OpenStep {
                    does: step.does(),
                    title: title.unwrap_or_else(|| step.line.clone()).into(),
                    files: match &whole {
                        Some(whole) => files_of(repository, whole, watch)?,
                        None => Vec::new(),
                    },
                    since: since(repository, watch)?,
                    commit: whole.or_else(|| step.commit.clone()),
                    waiting,
                };
                Began::Unsure(step, open)
            }
        })
    }
}

/// While commits are copied or undone, `sequencer/abort-safety` has the last commit that Git knows of.
fn pick(repository: &Repository, step: &Step, watch: &Watch<'_>) -> Result<How, GitError> {
    let since = number(repository, "sequencer/abort-safety");
    if since.is_some() && since == repository.last(watch)? {
        return Ok(How::Open);
    }
    let (Some(since), Some(whole)) = (since, whole(repository, step, watch)?) else {
        return Ok(How::Unsure);
    };
    let found = commits_since(repository, &since, watch)?;
    if step.undoes() {
        let is_named = |found: &About| names_as_undone(&found.message, whole.as_str());
        if found.iter().any(is_named) {
            return Ok(How::Done);
        }
    }
    if is_there(repository, step, &whole, &found, watch)? {
        Ok(How::Done)
    } else {
        Ok(How::Unsure)
    }
}

/// Says whether the history has this step for certain.
///
/// `found` are the commits since Git was certainly not there yet. An author, a title or a time proves nothing:
/// an AI tool makes several commits in one second, and changing one gives it a new time. Two things do:
///
/// - The app ended the step itself, and wrote its commit into the log of `HEAD`.
/// - Each file that the commit changes stands in `HEAD` as the commit left it. Making the step once more would
///   change nothing then, so nothing can get lost.
fn is_there(
    repository: &Repository,
    step: &Step,
    whole: &CommitId,
    found: &[About],
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let ours = commits_of_the_app(repository, whole, watch)?;
    if found.iter().any(|found| ours.contains(&found.commit)) {
        return Ok(true);
    }
    // These two change a message too, and a step that undoes leaves other files.
    if step.undoes() || step.joins() || step.edits_the_message() {
        return Ok(false);
    }
    // A commit in its right place stays as it is.
    if repository.last(watch)?.as_ref() == Some(whole) {
        return Ok(true);
    }
    let paths = |order: Order| {
        let answer = repository.ask(order, watch)?;
        let paths = answer
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty());
        Ok::<BTreeSet<Vec<u8>>, GitError>(paths.map(<[u8]>::to_vec).collect())
    };
    // For a commit that joins two branches Git lists nothing here.
    let changes = paths(
        files_between()
            .fixed("--root")
            .fixed("--no-commit-id")
            .word(whole.word()),
    )?;
    if changes.is_empty() {
        return Ok(false);
    }
    let differ = paths(files_between().word(whole.word()).fixed("HEAD"))?;
    Ok(changes.is_disjoint(&differ))
}

/// Names files with an old and a new name both, and also submodules, whatever the settings say. The project can
/// hide a submodule with `ignore = all`.
///
/// <https://git-scm.com/docs/git-diff-tree>
fn files_between() -> Order {
    Order::look(&["diff-tree", "-r", "-z", "--name-only", "--no-renames"]).fixed(SUBMODULES_TOO)
}

/// A rebase notes what it made of each commit that it is done with.
fn in_a_rebase(repository: &Repository, step: &Step, watch: &Watch<'_>) -> Result<How, GitError> {
    let has = |name: &str| repository.inside().join(name).exists();
    let rest = text(repository, REBASE).unwrap_or_default();
    // Git puts a step that it could not begin back into the list.
    if has(TO_CHANGE) && !step.joins()
        || steps_in(&rest)
            .first()
            .is_some_and(|next| next.is_same(step))
    {
        return Ok(How::Done);
    }
    match step.what.as_str() {
        // These change no file, and twice is the same as once.
        "label" | "l" | "reset" | "t" | "update-ref" | "u" => return Ok(How::Open),
        "exec" | "x" | "break" | "b" | "noop" | "drop" | "d" => return Ok(How::Done),
        _ => {}
    }
    let made_of = text(repository, MADE).unwrap_or_default();
    let pairs: Vec<(&str, &str)> = made_of
        .lines()
        .filter_map(|line| line.split_once(' '))
        .collect();
    let Some(whole) = whole(repository, step, watch)? else {
        return Ok(if has("MERGE_HEAD") {
            How::Done
        } else {
            How::Unsure
        });
    };
    // When the person wants a step once more, Git notes it before that. It stands in the step again then.
    let stands_in_it = number(repository, STOPPED).as_ref() == Some(&whole);
    if !stands_in_it && pairs.iter().any(|(old, _)| *old == whole.as_str()) {
        return Ok(How::Past);
    }
    let last = repository.last(watch)?;
    // Only then nothing came since the last step that is done, neither from Git nor from a person.
    if last.as_ref() != Some(&whole) && last == last_of_the_rebase(repository, watch)? {
        // After a stop it can be the wish of the person that nothing is left of it.
        return Ok(if has(STOPPED) { How::Unsure } else { How::Open });
    }
    let found = match last_of_the_rebase(repository, watch)? {
        Some(since) => commits_since(repository, &since, watch)?,
        None => Vec::new(),
    };
    if is_there(repository, step, &whole, &found, watch)? {
        Ok(How::Past)
    } else {
        Ok(How::Unsure)
    }
}

/// Returns the last commit that Git knows of in this rebase.
fn last_of_the_rebase(
    repository: &Repository,
    watch: &Watch<'_>,
) -> Result<Option<CommitId>, GitError> {
    let made = text(repository, MADE).unwrap_or_default();
    let last = made.lines().last().and_then(|line| line.split_once(' '));
    if let Some(last) = last.and_then(|(_, new)| CommitId::read(new)) {
        return Ok(Some(last));
    }
    // Git leaves commits alone that stand in their place already. Then it began behind them.
    let begun = steps_in(&text(repository, BEGUN).unwrap_or_default());
    if let Some(last) = repository.last(watch)?
        && begun.iter().any(|step| step.commit.as_ref() == Some(&last))
    {
        return Ok(Some(last));
    }
    Ok(number(repository, "rebase-merge/onto"))
}

/// Lists the commits since the last one that Git knows of.
fn since(repository: &Repository, watch: &Watch<'_>) -> Result<Vec<NamedCommit>, GitError> {
    let from = [APPLIED, "sequencer/abort-safety"];
    let from = match from.iter().find_map(|name| number(repository, name)) {
        Some(from) => Some(from),
        None => last_of_the_rebase(repository, watch)?,
    };
    let Some(from) = from else {
        return Ok(Vec::new());
    };
    let found = commits_since(repository, &from, watch)?;
    let named = found.into_iter().map(|about| NamedCommit {
        commit: about.commit,
        title: about.message.lines().next().unwrap_or_default().into(),
    });
    Ok(named.collect())
}

fn commits_since(
    repository: &Repository,
    from: &CommitId,
    watch: &Watch<'_>,
) -> Result<Vec<About>, GitError> {
    let range = Word::name(&Foreign::<String>::from(format!("{from}..HEAD")))?;
    about(repository, looking().fixed(MOST).word(range), watch)
}

/// Lists the files that a commit changed.
fn files_of(
    repository: &Repository,
    commit: &CommitId,
    watch: &Watch<'_>,
) -> Result<Vec<RepoPath>, GitError> {
    let order = looking()
        .fixed("--no-walk")
        .fixed("--format=")
        .word(commit.word());
    let order = order
        .fixed("--first-parent")
        .fixed("--name-only")
        .fixed("--no-renames")
        .fixed(SUBMODULES_TOO)
        .fixed("--");
    let answer = repository.ask(order, watch)?;
    let names = answer.split(|byte| *byte == 0);
    let names = names.filter(|name| !name.is_empty());
    Ok(names.map(RepoPath::from_git).collect())
}

struct About {
    commit: CommitId,
    message: String,
}

impl About {
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.splitn(2, '\n');
        Some(Self {
            commit: CommitId::read(parts.next()?)?,
            message: parts.next()?.to_owned(),
        })
    }
}

fn looking() -> Order {
    Order::look(&["log", "-z", "--no-show-signature"])
}

fn about(repository: &Repository, order: Order, watch: &Watch<'_>) -> Result<Vec<About>, GitError> {
    let order = order.fixed("--format=%H%n%B");
    let answer = repository.ask(order, watch)?;
    let answer = String::from_utf8_lossy(&answer);
    Ok(answer.split('\0').filter_map(About::read).collect())
}

fn about_one(
    repository: &Repository,
    commit: &CommitId,
    watch: &Watch<'_>,
) -> Result<Option<About>, GitError> {
    let order = looking().fixed("--no-walk").word(commit.word());
    Ok(about(repository, order, watch)?.into_iter().next())
}

/// Returns the whole number of the commit of a step.
pub(super) fn whole(
    repository: &Repository,
    step: &Step,
    watch: &Watch<'_>,
) -> Result<Option<CommitId>, GitError> {
    let Some(commit) = &step.commit else {
        return Ok(None);
    };
    let name = Foreign::<String>::from(format!("{commit}^{{commit}}"));
    repository.commit_at(Word::name(&name)?, watch)
}

/// Finds `This reverts commit <number>`, which Git writes in English on every computer.
fn names_as_undone(message: &str, commit: &str) -> bool {
    let mut behind = message.split("This reverts commit ").skip(1);
    behind.any(|text| {
        let end = text.find(|sign: char| !sign.is_ascii_hexdigit());
        let number = end.map_or(text, |end| text.get(..end).unwrap_or_default());
        number.len() >= 4 && commit.starts_with(number)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commits_of_a_plan_are_read() {
        let plan = "label onto\n\nreset onto\npick 7c49aba One\nmerge -C 989cebd side # Join\n\
                    # pick aaaaaaa\nexec make\nrevert dbc9385 Three\n";
        let steps = steps_in(plan);
        let commits = steps.iter().filter_map(|step| step.commit.as_ref());
        let numbers: Vec<&str> = commits.map(CommitId::as_str).collect();
        assert_eq!(numbers, ["7c49aba", "989cebd", "dbc9385"]);
        let undone = steps.iter().filter(|step| step.undoes());
        assert_eq!(undone.count(), 1);
        // A branch can have a name like a number.
        let named = Step::read("merge abcdef1 # Join").map(|step| step.commit);
        assert_eq!(named, Some(None));
    }

    #[test]
    fn a_message_names_the_commit_that_it_undoes() {
        let commit = "7c49aba1234567890123456789012345678901234";
        for (message, expected) in [
            (
                format!("Revert \"A\"\n\nThis reverts commit {commit}.\n"),
                true,
            ),
            (
                "This reverts commit 7c49aba (A, 2026-12-30).".to_owned(),
                true,
            ),
            ("This reverts commit 7c49abb.".to_owned(), false),
            ("This reverts commit .".to_owned(), false),
            ("Something else".to_owned(), false),
        ] {
            assert_eq!(names_as_undone(&message, commit), expected, "{message}");
        }
    }
}
