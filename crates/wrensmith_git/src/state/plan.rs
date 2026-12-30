// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use crate::commit::commits_of_the_app;
use crate::names::CommitId;
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// The list of commits that are copied or undone, with the present one first.
const PICKS: &str = "sequencer/todo";
/// The list of a rebase, without the present one.
const REBASE: &str = "rebase-merge/git-rebase-todo";
/// What a rebase began with, the present one last.
const BEGUN: &str = "rebase-merge/done";
/// Each commit that a rebase is done with, and the one that it made of it.
const MADE: &str = "rebase-merge/rewritten-list";
/// It is there when a rebase stopped in a commit by itself.
const STOPPED: &str = "rebase-merge/stopped-sha";
/// It is there when the commit was made, and the rebase stopped for the person to change it.
const TO_CHANGE: &str = "rebase-merge/amend";
/// Linux gives a file the time of its last tick, which is some milliseconds old.
const TICK: Duration = Duration::from_millis(20);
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
        let words: Vec<&str> = line.split(' ').collect();
        let (what, behind) = words.split_first()?;
        if what.is_empty() || what.starts_with('#') {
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
    /// The commit that is copied, undone or moved. Joining two branches in a rebase can have none.
    pub commit: Option<CommitId>,
    /// The first line of its message, or the line in the list of Git.
    pub title: Foreign<String>,
}

/// How far the step came that Git began last.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Began {
    /// It is done, or the person is in the middle of it.
    Done,
    /// It is certainly not done.
    Open(Step),
    /// Only the person can say it.
    Unsure(Step, OpenStep),
}

fn steps_in(list: &str) -> Vec<Step> {
    list.lines().filter_map(Step::read).collect()
}

/// Reads a file of Git, or nothing when it is not there.
fn text(repository: &Repository, name: &str) -> Option<String> {
    let text = fs::read(repository.inside().join(name)).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// Reads a file of Git with one number in it.
fn number(repository: &Repository, name: &str) -> Option<CommitId> {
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

/// Returns a rebase list that begins with this step again.
pub(crate) fn rebase_list_with(repository: &Repository, step: &Step) -> String {
    let rest = text(repository, REBASE).unwrap_or_default();
    format!("{}\n{rest}", step.line)
}

/// Finds out how far the step came that Git began last.
///
/// Git goes on with the step after it, also when it was killed in the middle or when somebody ran
/// `git reset --hard`. Then a commit would be missing. Making one a second time is as wrong, because it can
/// undo what the person decided. So only what is certain counts, and for the rest the person is asked.
/// <https://github.com/git/git/blob/v2.98.0/sequencer.c>
pub(crate) fn began(repository: &Repository, watch: &Watch<'_>) -> Result<Began, GitError> {
    if let Some(steps) = picks(repository) {
        return steps.into_iter().next().map_or(Ok(Began::Done), |step| {
            let how = pick(repository, &step, watch)?;
            how.with(repository, step, watch)
        });
    }
    let begun = text(repository, BEGUN).unwrap_or_default();
    let Some(step) = begun.lines().last().and_then(Step::read) else {
        return Ok(Began::Done);
    };
    let how = in_a_rebase(repository, &step, watch)?;
    how.with(repository, step, watch)
}

/// What is known about a step.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum How {
    Done,
    Open,
    Unsure,
}

impl How {
    fn with(
        self,
        repository: &Repository,
        step: Step,
        watch: &Watch<'_>,
    ) -> Result<Began, GitError> {
        Ok(match self {
            Self::Done => Began::Done,
            Self::Open => Began::Open(step),
            Self::Unsure => {
                let whole = whole(repository, &step, watch)?;
                let about = match &whole {
                    Some(whole) => about_one(repository, whole, watch)?,
                    None => None,
                };
                let title = about.and_then(|about| about.message.lines().next().map(str::to_owned));
                let title = title.unwrap_or_else(|| step.line.clone()).into();
                let commit = whole.or_else(|| step.commit.clone());
                Began::Unsure(step, OpenStep { commit, title })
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
    let range = Word::name(&Foreign::<String>::from(format!("{since}..HEAD")))?;
    let found = about(repository, looking().fixed(MOST).word(range), watch)?;
    // The app names the commit in the log of `HEAD` when it ends such a step.
    let ours = commits_of_the_app(repository, &whole, watch)?;
    if found.iter().any(|found| ours.contains(&found.commit)) {
        return Ok(How::Done);
    }
    if step.undoes() {
        let is_named = |found: &About| names_as_undone(&found.message, whole.as_str());
        let is_done = found.iter().any(is_named);
        return Ok(if is_done { How::Done } else { How::Unsure });
    }
    let Some(wanted) = about_one(repository, &whole, watch)? else {
        return Ok(How::Unsure);
    };
    let copies = found.iter().filter(|found| found.author == wanted.author);
    // The one before can have the same author and second. That copy is older than the list, which Git writes
    // when it begins with a step.
    let is_newer = |copy: &About| is_newer_than_the_list(repository, copy, found.len() == 1);
    let is_done = copies.into_iter().any(is_newer);
    Ok(if is_done { How::Done } else { How::Unsure })
}

/// Says whether a commit was certainly made after Git began with the present step.
fn is_newer_than_the_list(repository: &Repository, commit: &About, is_only_one: bool) -> bool {
    let when = |name: &str| {
        let file = repository.inside().join(name);
        file.metadata().and_then(|file| file.modified()).ok()
    };
    let second = |time: SystemTime| {
        time.duration_since(UNIX_EPOCH)
            .ok()
            .map(|time| time.as_secs())
    };
    let Some(list) = when(PICKS) else {
        return false;
    };
    if second(list + TICK).is_some_and(|list| commit.made > list) {
        return true;
    }
    // Within one second the log of `HEAD` tells it, which Git writes with each commit.
    let log = when("logs/HEAD").filter(|_| is_only_one);
    log.is_some_and(|log| {
        log > list + TICK && second(log).is_some_and(|log| log.abs_diff(commit.made) <= 1)
    })
}

/// A rebase notes what it made of each commit that it is done with.
fn in_a_rebase(repository: &Repository, step: &Step, watch: &Watch<'_>) -> Result<How, GitError> {
    let has = |name: &str| repository.inside().join(name).exists();
    let rest = text(repository, REBASE).unwrap_or_default();
    let is_back = |next: &Step| match (&next.commit, &step.commit) {
        (Some(next), Some(step)) => {
            next.as_str().starts_with(step.as_str()) || step.as_str().starts_with(next.as_str())
        }
        _ => next.line == step.line,
    };
    // Git puts a step that it could not begin back into the list.
    if has(TO_CHANGE) || steps_in(&rest).first().is_some_and(is_back) {
        return Ok(How::Done);
    }
    let is_fixup = match step.what.as_str() {
        // These change no file, and twice is the same as once.
        "label" | "l" | "reset" | "t" | "update-ref" | "u" => return Ok(How::Open),
        "exec" | "x" | "break" | "b" | "noop" | "drop" | "d" => return Ok(How::Done),
        "fixup" | "f" | "squash" | "s" => true,
        _ => false,
    };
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
    if pairs.iter().any(|(old, _)| *old == whole.as_str()) {
        return Ok(How::Done);
    }
    let last = repository.last(watch)?;
    let is_before = last.as_ref().is_some_and(|last| {
        let made = pairs.iter().any(|(_, new)| *new == last.as_str());
        made || number(repository, "rebase-merge/onto").as_ref() == Some(last)
    });
    if is_before {
        // After a stop it can be the wish of the person that nothing is left of it.
        return Ok(if has(STOPPED) { How::Unsure } else { How::Open });
    }
    let (Some(last), Some(wanted)) = (last, about_one(repository, &whole, watch)?) else {
        return Ok(How::Unsure);
    };
    // The last commit comes from no step before this one.
    let is_copy = about_one(repository, &last, watch)?
        .is_some_and(|last| !is_fixup && last.author == wanted.author);
    Ok(if is_copy { How::Done } else { How::Unsure })
}

/// What tells whether a commit is the copy of another one.
struct About {
    commit: CommitId,
    /// The name, the address and the time of the author. A copy keeps them.
    author: String,
    /// When it was made, in seconds.
    made: u64,
    message: String,
}

impl About {
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.splitn(4, '\n');
        Some(Self {
            commit: CommitId::read(parts.next()?)?,
            author: parts.next()?.to_owned(),
            made: parts.next()?.parse().ok()?,
            message: parts.next()?.to_owned(),
        })
    }
}

fn looking() -> Order {
    Order::look(&["log", "-z", "--no-show-signature"])
}

fn about(repository: &Repository, order: Order, watch: &Watch<'_>) -> Result<Vec<About>, GitError> {
    let order = order.fixed("--format=%H%n%an <%ae> %at%n%ct%n%B");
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
fn whole(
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
