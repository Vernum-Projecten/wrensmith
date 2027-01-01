// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use crate::names::CommitId;
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch, Words};

/// A commit that Git made for us.
#[derive(Debug)]
pub(super) struct Made {
    pub(super) commit: CommitId,
    /// Where `HEAD` was in the moment when it moved to this commit. Git compares that under a lock.
    pub(super) before: Option<CommitId>,
    /// The name of our entries in the logs.
    name: String,
    pub(super) words: Words,
}

/// So much from the end of the log is read. An entry has about 200 bytes.
const MOST: u64 = 1024 * 1024;

impl Repository {
    /// Lets Git make a commit, and says for certain whether it is there.
    ///
    /// A command that was stopped or that failed can have made it before, for example when a hook runs
    /// after it. The end of the command says nothing about that, and neither does `HEAD`, which others move
    /// too. The entry with our own name in the log of `HEAD` does.
    ///
    /// `step` is the commit that Git copies or undoes with this one.
    pub(super) fn make(
        &self,
        order: Order,
        step: Option<&CommitId>,
        watch: &Watch<'_>,
    ) -> Result<Made, GitError> {
        let name = own_name(step);
        let done = self.run_on_files(order.named_in_the_log(&name)?, None, watch);
        let done = done.and_then(|done| {
            if done.ended.went_well() {
                Ok(done.words)
            } else {
                Err(GitError::after(done))
            }
        });
        let watch = watch.without_stop();
        let entries = match (self.entries("HEAD", &name, &watch), &done) {
            (Err(error), Ok(_)) => return Err(error),
            (entries, _) => entries.unwrap_or_default(),
        };
        let (before, commit) = match (ends(&entries), entries.last(), &done) {
            (Some(ends), ..) => ends,
            // Changing a commit in the second in which it was made, to the same, makes the same one.
            (None, Some(last), Ok(_)) => last.clone(),
            (None, ..) => {
                return Err(done.map_or_else(
                    |error| error,
                    |words| GitError::with_words(Problem::StrangeAnswer, words),
                ));
            }
        };
        let words = match done {
            Ok(words) => words,
            // Git writes the log first and moves the branch after that, so it can have ended between.
            Err(error) if self.leads_to(&commit, &watch)? => error.words().clone(),
            Err(error) => return Err(error),
        };
        Ok(Made {
            commit,
            before,
            name,
            words,
        })
    }

    /// Returns our entries in the log of a branch or `HEAD`, the oldest one first.
    ///
    /// A hook that runs after a commit can change that commit again, and its Git takes over our name.
    fn entries(&self, of: &str, name: &str, watch: &Watch<'_>) -> Result<Vec<Entry>, GitError> {
        if !self.shared().join("reftable").exists() {
            let around = if of == "HEAD" {
                self.inside()
            } else {
                self.shared()
            };
            let mut text = Vec::new();
            let mut file = File::open(around.join("logs").join(of))?;
            let start = file.metadata()?.len().saturating_sub(MOST);
            file.seek(SeekFrom::Start(start))?;
            // Others can write on while this reads.
            file.take(2 * MOST).read_to_end(&mut text)?;
            return Ok(find(&String::from_utf8_lossy(&text), name));
        }
        // With tables there is no such file. The newest entry comes first here.
        let order = Order::look(&["log", "--walk-reflogs", "--max-count=500"]);
        let order = order.fixed("--format=%H %gs");
        let of = Word::name(&Foreign::<String>::from(of))?;
        let answer = self.ask(order.word(of).fixed("--"), watch)?;
        let answer = String::from_utf8_lossy(&answer);
        let lines: Vec<(&str, &str)> = answer.lines().filter_map(|l| l.split_once(' ')).collect();
        // The commit before an entry is the one in the line below it.
        let before = lines.iter().skip(1).map(Some).chain([None]);
        let entries = lines.iter().zip(before).filter_map(|(now, before)| {
            let commit = CommitId::read(now.0).filter(|_| now.1.starts_with(name))?;
            Some((before.and_then(|(id, _)| CommitId::read(id)), commit))
        });
        let mut entries: Vec<Entry> = entries.collect();
        entries.reverse();
        Ok(entries)
    }

    /// Returns where `HEAD` was since it stood at this commit, also before and after our own last command.
    pub(crate) fn head_since(
        &self,
        commit: &CommitId,
        watch: &Watch<'_>,
    ) -> Result<Vec<CommitId>, GitError> {
        let entries = entries_if_any(self.entries("HEAD", "", watch))?;
        let start = entries.iter().rposition(|(_, after)| after == commit);
        // Without a log until now, only our own entry is there.
        let start = start.map_or(entries.len().saturating_sub(1), |at| at.saturating_add(1));
        let since = entries.into_iter().skip(start);
        Ok(since
            .flat_map(|(before, after)| before.into_iter().chain([after]))
            .collect())
    }

    /// Counts how often `HEAD` came to this commit.
    pub(crate) fn visits(&self, commit: &CommitId, watch: &Watch<'_>) -> Result<usize, GitError> {
        let entries = entries_if_any(self.entries("HEAD", "", watch))?;
        let there = entries.iter().filter(|(_, after)| after == commit);
        Ok(there.count())
    }

    /// Returns where `HEAD` went after it had come to this commit so many times.
    pub(crate) fn heads_since(
        &self,
        commit: &CommitId,
        visit: usize,
        watch: &Watch<'_>,
    ) -> Result<Vec<CommitId>, GitError> {
        let entries = entries_if_any(self.entries("HEAD", "", watch))?;
        let places = entries.iter().enumerate();
        let places: Vec<usize> = places
            .filter(|(_, (_, after))| after == commit)
            .map(|(at, _)| at.saturating_add(1))
            .collect();
        // Only the end of a very long log is read, so the first ones can be gone.
        let start = places.get(visit.saturating_sub(1)).or(places.last());
        let since = entries.into_iter().skip(start.copied().unwrap_or_default());
        Ok(since.map(|(_, after)| after).collect())
    }

    fn leads_to(&self, commit: &CommitId, watch: &Watch<'_>) -> Result<bool, GitError> {
        let order = Order::look(&["merge-base", "--is-ancestor"]);
        let done = self.run(order.word(commit.word()).fixed("HEAD"), watch)?;
        Ok(done.ended.went_well())
    }

    /// Takes our commit away again, when nothing came after it. Then this is an error, and otherwise it
    /// returns what to tell beside the commit.
    pub(super) fn take_back(&self, made: &Made, watch: &Watch<'_>) -> Result<GitError, GitError> {
        let crossed = |commit: &CommitId| Ok(Problem::Crossed(commit.clone()).into());
        let Some(before) = &made.before else {
            return crossed(&made.commit);
        };
        let Some(went_to) = self.went_to(made, watch)? else {
            return crossed(before);
        };
        // Git compares the last word with the present commit under its lock.
        // https://git-scm.com/docs/git-update-ref
        let order = Order::work(&["update-ref", "--no-deref", "-m"])
            .fixed("reset: another commit came first")
            .word(Word::name(&Foreign::<String>::from(went_to))?);
        let order = order.word(before.word()).word(made.commit.word());
        let is_back = self.run(order, watch)?.ended.went_well();
        // Somebody can have made another branch from our commit, and work there now.
        if is_back && !self.leads_to(&made.commit, watch)? {
            Err(self.came_first().into())
        } else {
            crossed(before)
        }
    }

    /// Returns the full name of the branch that our commit went to, as long as it is the last one there.
    ///
    /// `HEAD` can stand for another branch by now. Only the right one has our name in its log.
    fn went_to(&self, made: &Made, watch: &Watch<'_>) -> Result<Option<String>, GitError> {
        let order = Order::look(&["for-each-ref", "--format=%(refname)", "--points-at"]);
        let order = order.word(made.commit.word()).fixed("refs/heads/");
        let names = self.ask(order, watch)?;
        for name in String::from_utf8_lossy(&names).lines() {
            if self
                .entries(name, &made.name, watch)
                .is_ok_and(|ours| !ours.is_empty())
            {
                return Ok(Some(name.to_owned()));
            }
        }
        // Without a branch the commit went to `HEAD` itself.
        let order = Order::look(&["symbolic-ref", "--quiet", "HEAD"]);
        let has_branch = self.run(order, watch)?.ended.went_well();
        Ok((!has_branch).then(|| "HEAD".to_owned()))
    }
}

/// Where a branch was before an entry in its log, and after it.
type Entry = (Option<CommitId>, CommitId);

/// Finds our entries in a log, the oldest one first.
///
/// <https://git-scm.com/docs/git-update-ref#_logging_updates>
fn find(log: &str, name: &str) -> Vec<Entry> {
    let entries = log.lines().filter_map(|line| {
        let (numbers, message) = line.split_once('\t')?;
        let mut numbers = message.starts_with(name).then(|| numbers.split(' '))?;
        let before = CommitId::read(numbers.next()?)?;
        let commit = CommitId::read(numbers.next()?)?;
        Some(((!before.is_nothing()).then_some(before), commit))
    });
    entries.collect()
}

/// Returns where the first of our entries came from, and where the last one went.
///
/// A hook that stashes files goes from a commit to the same one, and that is no commit.
fn ends(ours: &[Entry]) -> Option<Entry> {
    let mut ours = ours
        .iter()
        .filter(|(before, commit)| before.as_ref() != Some(commit));
    let (before, commit) = ours.next()?;
    let commit = ours.next_back().map_or(commit, |(_, last)| last);
    Some((before.clone(), commit.clone()))
}

/// Makes a name that no other entry has. The person sees it in `git reflog`.
///
/// One that ends a step of Git has the commit of that step at its start.
fn own_name(step: Option<&CommitId>) -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let time = time.unwrap_or_default().as_nanos();
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    format!(
        "{}{time:x}-{:x}-{next})",
        start_of_name(step),
        std::process::id()
    )
}

fn start_of_name(step: Option<&CommitId>) -> String {
    match step {
        Some(step) => format!("commit (Wrensmith for {step} "),
        None => "commit (Wrensmith ".to_owned(),
    }
}

/// A repository can be without a log. Then it has no entries.
fn entries_if_any(entries: Result<Vec<Entry>, GitError>) -> Result<Vec<Entry>, GitError> {
    match entries {
        Err(error) if matches!(error.problem(), Problem::Files(_)) => Ok(Vec::new()),
        entries => entries,
    }
}

/// Returns the commits with which the app ended this step of Git. Without a log it finds none.
pub(crate) fn commits_of_the_app(
    repository: &Repository,
    step: &CommitId,
    watch: &Watch<'_>,
) -> Result<Vec<CommitId>, GitError> {
    let entries = repository.entries("HEAD", &start_of_name(Some(step)), watch);
    let entries = entries_if_any(entries)?;
    Ok(entries.into_iter().map(|(_, commit)| commit).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_with_our_name_is_found() {
        let (zero, one, two) = ("0".repeat(40), "1".repeat(40), "2".repeat(40));
        let log = format!(
            "{zero} {one} Ann <a@b> 1 +0000\tcommit (Wrensmith a): One\n\
             {one} {two} Ann <a@b> 2 +0000\tcommit (Wrensmith b): Two\n\
             {two} {one} Ann <a@b> 3 +0000\treset: moving to HEAD~1\n\
             {one} {two} Ann <a@b> 4 +0000\tcommit (Wrensmith d): Four\n\
             {two} {zero} Ann <a@b> 4 +0000\tcommit (Wrensmith d): Four, by a hook\n"
        );
        let id = |text: &str| CommitId::read(text);
        let found = |name| ends(&find(&log, name)).map(|(before, commit)| (before, Some(commit)));
        assert_eq!(found("commit (Wrensmith a)"), Some((None, id(&one))));
        assert_eq!(found("commit (Wrensmith b)"), Some((id(&one), id(&two))));
        assert_eq!(found("commit (Wrensmith d)"), Some((id(&one), id(&zero))));
        assert_eq!(found("commit (Wrensmith c)"), None);
        let stashed = format!("{one} {one} Ann <a@b> 1 +0000\tcommit (Wrensmith a): reset");
        assert_eq!(ends(&find(&stashed, "commit (Wrensmith a)")), None);
    }

    #[test]
    fn no_two_names_are_the_same() {
        assert_ne!(own_name(None), own_name(None));
    }
}
