// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use crate::names::CommitId;
use crate::problem::GitError;
use crate::repository::Repository;
use crate::run::{Order, Watch};

/// The list of commits that are copied or undone, with the present one first.
pub(super) const PICKS: &str = "sequencer/todo";
/// The list of a rebase, without the present one.
const REBASE: &str = "rebase-merge/git-rebase-todo";
/// What a rebase began with, the present one last.
const BEGUN: &str = "rebase-merge/done";
/// The commits that a rebase made again.
const MADE: [&str; 2] = [
    "rebase-merge/rewritten-list",
    "rebase-merge/rewritten-pending",
];
/// It is there when a rebase stopped by itself, for a conflict or for the person.
const STOPPED: &str = "rebase-merge/stopped-sha";
/// Nobody makes more commits than this between two steps.
const MOST: &str = "--max-count=1000";

/// A line in a list of Git with a commit, such as `pick 7c49aba Title` or `merge -C 7c49aba name # Title`.
///
/// <https://git-scm.com/docs/git-rebase#_interactive_mode>
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Step {
    /// The whole line.
    pub(crate) line: String,
    /// Whether the commit is undone. Otherwise it is copied.
    pub(crate) undoes: bool,
    /// The commit. Its number can be a short one.
    pub(crate) commit: CommitId,
}

impl Step {
    fn read(line: &str) -> Option<Self> {
        let mut words = line.split(' ').filter(|word| !word.starts_with('-'));
        let what = words.next().filter(|what| !what.starts_with('#'))?;
        Some(Self {
            line: line.to_owned(),
            undoes: what == "revert",
            commit: words.next().and_then(CommitId::read_short)?,
        })
    }
}

fn steps_in(list: &str) -> Vec<Step> {
    list.lines().filter_map(Step::read).collect()
}

/// Reads a file of Git, or nothing when it is not there.
fn text(repository: &Repository, name: &str) -> Option<String> {
    let text = fs::read(repository.inside().join(name)).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// Returns the commits that are copied or undone, with the present one first.
pub(super) fn picks(repository: &Repository) -> Option<Vec<Step>> {
    text(repository, PICKS).map(|list| steps_in(&list))
}

/// Returns the commits that Git still makes when the person goes on.
pub(crate) fn still_to_come(repository: &Repository) -> Vec<CommitId> {
    let lists = [PICKS, REBASE].into_iter();
    let lists = lists.filter_map(|list| text(repository, list));
    lists
        .flat_map(|list| steps_in(&list))
        .map(|step| step.commit)
        .collect()
}

/// Returns a rebase list that begins with this step again.
pub(crate) fn rebase_list_with(repository: &Repository, step: &Step) -> String {
    let rest = text(repository, REBASE).unwrap_or_default();
    format!("{}\n{rest}", step.line)
}

/// Returns the step that Git began and did not end, when neither a conflict nor the person holds it up.
///
/// Git goes on with the step after it, so its commit would be missing. That happens when Git is killed, and
/// after `git reset --hard` in a terminal. `sequencer/abort-safety` alone does not tell it: Git writes the
/// list for the next step before that file, so both can be from another moment.
/// <https://github.com/git/git/blob/v2.98.0/sequencer.c>
///
/// So this looks for the commit itself. Where it is not certain that it is there, the step counts as open.
/// Making it again changes nothing then, or gives a conflict that the person sees.
pub(crate) fn unmade(repository: &Repository, watch: &Watch<'_>) -> Result<Option<Step>, GitError> {
    if let Some(first) = picks(repository).and_then(|steps| steps.into_iter().next()) {
        let since = text(repository, "sequencer/abort-safety");
        let is_made = is_made(repository, &first, since.as_deref(), PICKS, watch)?;
        return Ok((!is_made).then_some(first));
    }
    if repository.inside().join(STOPPED).exists() {
        return Ok(None);
    }
    let begun = text(repository, BEGUN).unwrap_or_default();
    let Some(last) = begun.lines().last().and_then(Step::read) else {
        return Ok(None);
    };
    let rest = text(repository, REBASE).unwrap_or_default();
    // Git puts a step that it could not begin back into the list.
    let is_back = |next: &Step| {
        let [next, last] = [&next.commit, &last.commit].map(CommitId::as_str);
        next.starts_with(last) || last.starts_with(next)
    };
    if steps_in(&rest).first().is_some_and(is_back) {
        return Ok(None);
    }
    let made = MADE.iter().filter_map(|list| text(repository, list));
    let made: BTreeSet<String> = made
        .flat_map(|list| {
            let first = |line: &str| line.split(' ').next().map(str::to_owned);
            list.lines().filter_map(first).collect::<Vec<_>>()
        })
        .collect();
    if made
        .iter()
        .any(|made| made.starts_with(last.commit.as_str()))
    {
        return Ok(None);
    }
    let since = text(repository, "rebase-merge/onto");
    let is_made = is_made(repository, &last, since.as_deref(), REBASE, watch)?;
    Ok((!is_made).then_some(last))
}

/// What tells whether a commit is the copy of another one.
struct About {
    /// The name, the address and the time of the author. A copy keeps them.
    author: String,
    /// When it was made, in seconds.
    made: u64,
    message: String,
}

impl About {
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.splitn(3, '\n');
        let (author, made) = (parts.next()?.to_owned(), parts.next()?.parse().ok()?);
        let message = parts.next()?.to_owned();
        Some(Self {
            author,
            made,
            message,
        })
    }

    fn title(&self) -> Option<&str> {
        self.message.lines().next()
    }
}

fn about(repository: &Repository, order: Order, watch: &Watch<'_>) -> Result<Vec<About>, GitError> {
    let order = order.fixed("--format=%an <%ae> %at%n%ct%n%B");
    let answer = repository.ask(order, watch)?;
    let answer = String::from_utf8_lossy(&answer);
    Ok(answer.split('\0').filter_map(About::read).collect())
}

/// Says whether the commit of a step is among those that were made since then, or is the last one.
fn is_made(
    repository: &Repository,
    step: &Step,
    since: Option<&str>,
    list: &str,
    watch: &Watch<'_>,
) -> Result<bool, GitError> {
    let looking = |more: &[&'static str]| {
        let words = ["log", "-z", "--no-show-signature"];
        let words: Vec<&str> = words.iter().chain(more).copied().collect();
        Order::look(&words)
    };
    let Some(whole) = repository.commit_at(as_commit(step.commit.as_str())?, watch)? else {
        return Ok(false);
    };
    let wanted = looking(&["--no-walk"]).word(whole.word());
    let Some(wanted) = about(repository, wanted, watch)?.into_iter().next() else {
        return Ok(false);
    };
    let mut found = about(repository, looking(&["--max-count=1", "HEAD"]), watch)?;
    let since = since.and_then(|since| CommitId::read(since.trim()));
    let since = since.filter(|since| !since.is_nothing());
    if let Some(since) = since {
        let range = Word::name(&Foreign::<String>::from(format!("{since}..HEAD")))?;
        found.extend(about(repository, looking(&[MOST]).word(range), watch)?);
    }
    // Git writes the list when it begins with a step.
    let begun = fs::metadata(repository.inside().join(list)).and_then(|list| list.modified());
    let begun = begun.unwrap_or_else(|_unknown| SystemTime::now());
    let begun = begun
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Ok(found.iter().any(|found| {
        if step.undoes {
            return names_as_undone(&found.message, whole.as_str());
        }
        // The person can give it another title. Two commits of one second are told apart by the title, or
        // by the moment when this one was made.
        found.author == wanted.author && (found.title() == wanted.title() || found.made > begun)
    }))
}

fn as_commit(name: &str) -> Result<Word, GitError> {
    let name = Foreign::<String>::from(format!("{name}^{{commit}}"));
    Ok(Word::name(&name)?)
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
        let numbers: Vec<&str> = steps.iter().map(|step| step.commit.as_str()).collect();
        assert_eq!(numbers, ["7c49aba", "989cebd", "dbc9385"]);
        let undone: Vec<bool> = steps.iter().map(|step| step.undoes).collect();
        assert_eq!(undone, [false, false, true]);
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
