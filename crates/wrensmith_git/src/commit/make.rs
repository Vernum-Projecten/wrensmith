// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeSet;
use std::fs;

use wrensmith_process::Word;
use wrensmith_project::Foreign;

use super::chosen::{are_marks_in, check, whole, with_marks};
use crate::changes::{Choice, ChosenLines, HowMuch};
use crate::index::{Entry, PrivateIndex};
use crate::names::{CommitId, RepoPath};
use crate::problem::{GitError, Problem};
use crate::repository::Repository;
use crate::run::{Order, Watch, Words};
use crate::state::{Change, ChangedFile, GoingOn, InIndex, State};

/// What a commit should be.
#[derive(Clone, Debug)]
pub struct NewCommit {
    /// The message. The first line is its title.
    pub message: String,
    /// What it holds. Everything else stays as it is, also in the index.
    ///
    /// While two branches are joined, the commit also holds what Git joined by itself.
    pub what: Vec<Choice>,
    /// The commit whose place it takes: [`LastCommit::commit`] as the person saw it. Then `what` can be
    /// empty, to change the message only. Ask first when [`LastCommit::is_on_a_server`] says so.
    pub replaces: Option<CommitId>,
    /// Whether a version of a chosen file may go that only the index has. See
    /// [`Problem::IndexHasMore`].
    pub index_can_go: bool,
    /// Whether the lines that Git puts around a conflict may be in the commit. Ask the person first. See
    /// [`Problem::HasMarks`].
    pub marks_can_stay: bool,
}

/// A commit that was made.
#[derive(Debug)]
#[non_exhaustive]
pub struct Committed {
    /// Its number.
    pub commit: CommitId,
    /// What hooks and Git said. A hook can warn about something without saying no.
    pub words: Words,
    /// Why the index does not know the commit yet. The commit itself is whole. The next look at the state
    /// can show its files as changed until this is solved.
    ///
    /// With [`Problem::Crossed`] another program made a commit in the same moment.
    pub left: Option<GitError>,
}

/// The last commit, to change it.
#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub struct LastCommit {
    /// Its number.
    pub commit: CommitId,
    /// Its whole message.
    pub message: Foreign<String>,
    /// Whether a branch on a server has it already. Others can have built on it then.
    pub is_on_a_server: bool,
}

/// A message that Git proposes is short. More than this is no message.
const LONGEST_MESSAGE: u64 = 1024 * 1024;

impl Repository {
    /// Makes a commit from what the person chose.
    ///
    /// Git makes it, so hooks run and it is signed as in a terminal. The index of the person only
    /// changes for the files of the commit, and only when there is one.
    ///
    /// # Errors
    ///
    /// Returns a [`GitError`] when there is no commit. The files and the index are as they were, except for
    /// what a hook changed, and for files that were chosen in the middle of a merge. With
    /// [`Problem::ChangedMeanwhile`] another commit came first, also one that came just before ours.
    pub fn commit(&self, new: &NewCommit, watch: &Watch<'_>) -> Result<Committed, GitError> {
        if new.message.trim().is_empty() {
            return Err(Problem::NoMessage.into());
        }
        let state = self.state(watch)?;
        match &state.going_on {
            Some(going_on) if going_on.ends_with_a_commit() => {
                if new.replaces.is_some() {
                    return Err(Problem::GoingOn(going_on.clone()).into());
                }
                return self.commit_all(new, &state, watch);
            }
            Some(going_on @ (GoingOn::Rebase { .. } | GoingOn::Patches)) => {
                return Err(Problem::GoingOn(going_on.clone()).into());
            }
            _ => {}
        }
        if new.replaces.is_some() && new.replaces.as_ref() != state.head.last() {
            return Err(Problem::ChangedMeanwhile(Vec::new()).into());
        }
        let only_the_message = new.replaces.is_some() && new.what.is_empty();
        let chosen = if only_the_message {
            Vec::new()
        } else {
            check(&state, &new.what, new.index_can_go)?
        };
        if !new.marks_can_stay {
            no_marks(
                chosen
                    .iter()
                    .filter(|(_, choice)| matches!(choice, Choice::Whole(_))),
                self,
            )?;
        }
        self.person(watch)?;

        let index = PrivateIndex::copy_of(self)?;
        self.leave_out_the_rest(&state, &chosen, &index, watch)?;
        let mut entries = Vec::new();
        for (file, choice) in &chosen {
            match choice {
                Choice::Whole(_) => entries.extend(whole(file)),
                Choice::Lines(lines) => {
                    entries.extend(self.with_lines(file, lines, new.marks_can_stay, watch)?);
                }
            }
        }
        self.put_into_index(&entries, Some(&index), watch)?;
        if !only_the_message && self.is_like_the_last(&state, &index, watch)? {
            return Err(Problem::NothingToCommit.into());
        }
        let before = state.head.last();
        if self.last(watch)?.as_ref() != before {
            // The commit would undo what came in between.
            return Err(Problem::ChangedMeanwhile(Vec::new()).into());
        }
        // The command itself can be stopped, and what comes after it cannot.
        let _unfinished = self.runner().begin()?;
        let order = commit_order(new).with_index(index.file())?;
        let made = self.make(order, watch)?;
        // The index of the person does not know the commit yet. The commit is there, so it cannot be
        // stopped any more.
        let watch = watch.without_stop();
        let mut left = None;
        if made.before.as_ref() != before {
            // Another one came after our last look, and ours holds the old versions of its files.
            left = Some(self.take_back(&made, &watch)?);
        }
        let known = self.make_known(before, &made.commit, &watch);
        Ok(Committed {
            commit: made.commit,
            words: made.words,
            left: left.or(known.err()),
        })
    }

    /// Ends a merge with a commit of everything in the index, as Git asks for.
    fn commit_all(
        &self,
        new: &NewCommit,
        state: &State,
        watch: &Watch<'_>,
    ) -> Result<Committed, GitError> {
        let chosen = if new.what.is_empty() {
            Vec::new()
        } else {
            check(state, &new.what, new.index_can_go)?
        };
        let lines: Vec<RepoPath> = chosen
            .iter()
            .filter(|(_, choice)| matches!(choice, Choice::Lines(_)))
            .map(|(file, _)| file.path.clone())
            .collect();
        if !lines.is_empty() {
            return Err(Problem::OnlyWhole(lines).into());
        }
        let paths: BTreeSet<&RepoPath> = chosen.iter().map(|(file, _)| &file.path).collect();
        let is_open = |file: &&ChangedFile| {
            matches!(file.change, Change::Conflict(_)) && !paths.contains(&file.path)
        };
        let mut open: Vec<RepoPath> = state
            .files
            .iter()
            .filter(is_open)
            .map(|file| file.path.clone())
            .collect();
        if !open.is_empty() {
            open.sort();
            return Err(Problem::Conflicts(open).into());
        }
        if !new.marks_can_stay {
            // Somebody can have put a file into the index with the marks still in it.
            let in_index = state
                .files
                .iter()
                .filter(|file| file.index != InIndex::Nothing);
            let all = chosen.iter().map(|(file, _)| *file).chain(in_index);
            let mut marked = with_marks(all, self.top());
            marked.sort();
            marked.dedup();
            if !marked.is_empty() {
                return Err(Problem::HasMarks(marked).into());
            }
        }
        self.person(watch)?;
        let entries: Vec<Entry> = chosen.iter().flat_map(|(file, _)| whole(file)).collect();
        self.put_into_index(&entries, None, watch)?;
        // This is the index of the person, so it knows also what came in between.
        let made = self.make(commit_order(new), watch)?;
        Ok(Committed {
            commit: made.commit,
            words: made.words,
            left: None,
        })
    }

    /// Lets the index of the person know a commit that was made from another one.
    fn make_known(
        &self,
        before: Option<&CommitId>,
        commit: &CommitId,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let ours = self.paths_between(before, commit, watch)?;
        self.reset_in_index(&ours, None, watch)?;
        // A commit of the whole index that came before this line does not have our files.
        let last = self.last(watch)?.ok_or(Problem::StrangeAnswer)?;
        if last == *commit {
            return Ok(());
        }
        let now = self.paths_between(before, &last, watch)?;
        let now: BTreeSet<RepoPath> = now.into_iter().collect();
        if ours.iter().all(|path| now.contains(path)) {
            Ok(())
        } else {
            Err(Problem::Crossed(last).into())
        }
    }

    /// Takes everything out of a private index that somebody put there and that was not chosen.
    fn leave_out_the_rest(
        &self,
        state: &State,
        chosen: &[(&ChangedFile, &Choice)],
        index: &PrivateIndex,
        watch: &Watch<'_>,
    ) -> Result<(), GitError> {
        let chosen: BTreeSet<&RepoPath> = chosen.iter().map(|(file, _)| &file.path).collect();
        let mut rest = Vec::new();
        for file in &state.files {
            let is_in_index =
                file.index != InIndex::Nothing || matches!(file.change, Change::Conflict(_));
            if is_in_index && !chosen.contains(&file.path) {
                rest.push(file.path.clone());
                if let Change::Moved { from } = &file.change {
                    rest.push(from.clone());
                }
            }
        }
        self.reset_in_index(&rest, Some(index), watch)
    }

    /// Stores a file with only the chosen lines, and says what the index has to hold.
    fn with_lines(
        &self,
        file: &ChangedFile,
        lines: &ChosenLines,
        marks_can_stay: bool,
        watch: &Watch<'_>,
    ) -> Result<Vec<Entry>, GitError> {
        if lines.all() == HowMuch::Nothing {
            return Err(Problem::NothingChosen.into());
        }
        let changes = lines.changes();
        let gone = || Problem::ChangedMeanwhile(vec![file.path.clone()]);
        if matches!(file.change, Change::Conflict(_)) {
            return Err(Problem::OnlyWhole(vec![file.path.clone()]).into());
        }
        let old = match &changes.old_content {
            Some(id) => {
                if file.before.as_ref() != Some(id) {
                    return Err(gone().into());
                }
                let order = Order::look(&["cat-file", "blob"]).word(id.word());
                self.ask(order, watch)?
            }
            None if file.before.is_some() => return Err(gone().into()),
            None => Vec::new(),
        };
        let content = lines.added_to(&old).ok_or_else(gone)?;
        if !marks_can_stay && are_marks_in(&mut content.as_slice()) {
            return Err(Problem::HasMarks(vec![file.path.clone()]).into());
        }
        if changes.new.is_none() && lines.all() == HowMuch::All {
            return Ok(vec![Entry::Nothing(file.path.clone())]);
        }
        // The content is the one of Git already, so no filter may change it again.
        let order = Order::work(&["hash-object", "-w", "--stdin", "--no-filters"]).input(content);
        let id = CommitId::read(&self.line(order, watch)?).ok_or(Problem::StrangeAnswer)?;
        let version = changes.old.or(changes.new).ok_or(Problem::StrangeAnswer)?;
        let mut entries = Vec::new();
        if let Change::Moved { from } = &file.change {
            entries.push(Entry::Nothing(from.clone()));
        }
        entries.push(Entry::Content {
            path: file.path.clone(),
            kind: version.kind,
            content: id,
        });
        Ok(entries)
    }

    /// Says whether a commit of this index would hold the same as the last one.
    fn is_like_the_last(
        &self,
        state: &State,
        index: &PrivateIndex,
        watch: &Watch<'_>,
    ) -> Result<bool, GitError> {
        let order = Order::work(&["write-tree"]).with_index(index.file())?;
        let new = self.line(order, watch)?;
        let old = if state.head.last().is_some() {
            self.commit_at(Word::fixed("HEAD^{tree}"), watch)?
                .map(|tree| tree.to_string())
        } else {
            let order = Order::look(&["hash-object", "-t", "tree", "--stdin"]);
            Some(self.line(order, watch)?)
        };
        Ok(old.as_deref() == Some(new.as_str()))
    }

    /// Returns the files that differ between two commits, or all of the second one.
    pub(crate) fn paths_between(
        &self,
        old: Option<&CommitId>,
        new: &CommitId,
        watch: &Watch<'_>,
    ) -> Result<Vec<RepoPath>, GitError> {
        let order = match old {
            Some(old) => Order::look(&["diff-tree", "-r", "-z", "--name-only", "--no-renames"])
                .word(old.word()),
            None => Order::look(&["ls-tree", "-r", "-z", "--name-only"]),
        };
        let names = self.ask(order.word(new.word()), watch)?;
        Ok(as_paths(&names))
    }

    /// Returns the last commit with its message, to change it.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::NoCommit`] in a new repository, and another [`GitError`] when there is no
    /// answer.
    pub fn last_commit(&self, watch: &Watch<'_>) -> Result<LastCommit, GitError> {
        let commit = self.last(watch)?.ok_or(Problem::NoCommit)?;
        let order = Order::look(&["show", "--no-patch", "--no-show-signature", "--format=%B"]);
        let message = self.ask(order.word(commit.word()), watch)?;
        let order = Order::look(&["for-each-ref", "--count=1", "--format=x", "--contains"]);
        let order = order.word(commit.word()).fixed("refs/remotes/");
        let is_on_a_server = !self.ask(order, watch)?.is_empty();
        let message = String::from_utf8_lossy(&message);
        Ok(LastCommit {
            commit,
            message: message.trim_end().into(),
            is_on_a_server,
        })
    }

    /// Returns the message that Git proposes for the commit that ends a merge, or nothing.
    ///
    /// # Errors
    ///
    /// Returns [`Problem::Files`] when the file with it cannot be read.
    pub fn proposed_message(&self) -> Result<Option<Foreign<String>>, GitError> {
        let file = self.inside().join("MERGE_MSG");
        match fs::metadata(&file) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
            Ok(file) if file.len() > LONGEST_MESSAGE => return Ok(None),
            Ok(_) => {}
        }
        let text = fs::read(&file)?;
        let text = String::from_utf8_lossy(&text);
        // Git adds the names of the files with a conflict as a comment.
        let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
        let text = lines.join("\n").trim().to_owned();
        Ok((!text.is_empty()).then(|| text.into()))
    }
}

/// Makes sure that no file still has the marks of a conflict.
fn no_marks<'a>(
    chosen: impl Iterator<Item = &'a (&'a ChangedFile, &'a Choice)>,
    repository: &Repository,
) -> Result<(), GitError> {
    let marked = with_marks(chosen.map(|(file, _)| *file), repository.top());
    if marked.is_empty() {
        Ok(())
    } else {
        Err(Problem::HasMarks(marked).into())
    }
}

/// Splits names with a zero behind each.
pub(crate) fn as_paths(bytes: &[u8]) -> Vec<RepoPath> {
    let names = bytes.split(|byte| *byte == 0);
    names
        .filter(|name| !name.is_empty())
        .map(RepoPath::from_git)
        .collect()
}

fn commit_order(new: &NewCommit) -> Order {
    // The message is that of the person, so a line that starts with `#` stays.
    let words = ["commit", "--quiet", "--file=-", "--cleanup=whitespace"];
    let order = Order::work(&words).input(new.message.clone().into_bytes());
    if new.replaces.is_some() {
        order.fixed("--amend")
    } else {
        order
    }
}
